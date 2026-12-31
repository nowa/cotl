//! `math.sqrt`, `math.exp`, `math.log`, `math.sin`, `math.cos`, `math.atan2`, and `pow` where
//! it gives a `num`: each gives the one that is nearest to the exact result, so that every
//! machine and every host gives the same bits. What a system has for these does not promise
//! that. How the powers are worked out is in [`powers`], and the angles in [`angles`].
//!
//! IEEE 754 asks as much of a square root, and the processor gives it. A logarithm is
//! worked out here with whole numbers, to far more places than a `num` has, together with
//! how far off it may be at most. Where both ends of that stretch have the same nearest
//! `num`, it is the one. Where they have not, everything is worked out again with twice
//! the places. That ends always: no logarithm lies just between two numbers next to each
//! other, where no number of places would tell.
//!
//! Nearly always 128 bits are enough. [`quick`] tries with those first, in a small part of
//! the time, and what follows here is for the few that it leaves open.
//!
//! - The natural one of a `num` other than 1 is no fraction at all.
//! - With a base, say that `log(x, base)` is m / 2^k with an odd m of 2^53 or more, as each
//!   number between two is. Then x^(2^k) is base^m. Of both sides take the part without
//!   the factor 2: since m is odd, the one of x is the m-th power of a whole number. If
//!   that is 1, x and the base are powers of 2, with exponents below 1,100, and m is no
//!   more than those. If it is 3 or more, x is past any `num`.

mod angles;
mod powers;
mod quick;

use std::iter;

use super::given::Given;
use crate::failure::{FailureCode, Fallible, Work};
use crate::time::Zone;
use crate::value::Value;

pub(super) fn sqrt(given: &Given<'_>, _: &dyn Zone, _: &mut Work) -> Fallible<Value> {
    let x = given.num(0)?;
    if x < 0.0 {
        let message = "a number below 0 has no square root";
        return Err(given.fail(FailureCode::OutOfRange, message));
    }
    Ok(Value::num(x.sqrt()).expect("the root of a `num` that is not below 0 is one"))
}

pub(super) fn exp(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let x = given.num(0)?;
    work.count(LOG_UNITS)?;
    Value::num(powers::exp(x)).ok_or_else(|| {
        let message = "the power of *e* is past the range of a num";
        given.fail(FailureCode::OutOfRange, message)
    })
}

/// A number at a power, as the nearest `num`: infinite where it is past the range. A number
/// below 0 has a power that is whole, and 0 one that is not below 0.
pub(super) fn power(x: f64, power: f64) -> f64 {
    if x == 0.0 {
        return if power == 0.0 { 1.0 } else { 0.0 };
    }
    let size = powers::power(x.abs(), power);
    // Each `num` of 2^53 and more is even.
    let is_odd = x < 0.0 && power.abs() < 9_007_199_254_740_992.0 && power as i64 & 1 == 1;
    if is_odd { -size } else { size }
}

pub(super) fn log(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let x = given.num(0)?;
    let base = given.may_num(1)?;
    if x <= 0.0 {
        let message = "only a number above 0 has a logarithm";
        return Err(given.fail(FailureCode::OutOfRange, message));
    }
    if base.is_some_and(|base| base <= 0.0 || base == 1.0) {
        let message = "a base is above 0, and is not 1";
        return Err(given.fail(FailureCode::OutOfRange, message));
    }
    work.count(LOG_UNITS)?;
    let nearest = nearest_log(x, base);
    Ok(Value::num(nearest).expect("the logarithm of a `num` is in the range of one"))
}

pub(super) fn sin(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    of_angles(angles::sin(given.num(0)?), work)
}

pub(super) fn cos(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    of_angles(angles::cos(given.num(0)?), work)
}

pub(super) fn atan2(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    of_angles(angles::atan2(given.num(0)?, given.num(1)?), work)
}

fn of_angles(nearest: f64, work: &mut Work) -> Fallible<Value> {
    work.count(LOG_UNITS)?;
    Ok(Value::num(nearest).expect("none of them is past 4"))
}

/// What a logarithm counts beside its use, and a power and what is worked out of angles as
/// well, for about as many units take its time. The text of the language says it, so it is
/// the same wherever they are worked out.
pub(super) const LOG_UNITS: u64 = 99;

/// A number that is not below 0, with 64 bits before its point and the others behind it.
/// The lowest limb is the first.
type Fixed = Vec<u64>;

/// How many limbs behind the point are tried first: 320 bits. Of a result, 54 to 237 bits
/// behind the first tell then which `num` is nearest. No input is known that needs more:
/// the longest row of equal bits that was found is 101, where a number and its base are
/// both next to 1.
const LIMBS: usize = 5;

/// The logarithm of 2 in so many limbs, to spare half of the work.
const LOG_OF_2: [u64; LIMBS] = [
    0xe7b8_7620_6deb_ac98,
    0x8a0d_175b_8baa_fa2b,
    0x40f3_4326_7298_b62d,
    0xc9e3_b398_03f2_f6af,
    0xb172_17f7_d1cf_79ab,
];

/// The most that a logarithm of [`Log::of`] is off, in units of its last place, as a
/// power of 2. Each step of a sum is off by less than 4, a sum has fewer steps than its
/// places have bits, and the logarithm of 2 is taken up to 1,074 times. That is below
/// 2^24 for up to 2^11 bits, and [`Log::of`] adds what more bits take.
fn off_by(limbs: usize) -> usize {
    24 + limbs.div_ceil(32).ilog2() as usize * 2
}

/// The `num` nearest to the logarithm of `x` to the base, or to the natural one.
fn nearest_log(x: f64, base: Option<f64>) -> f64 {
    quick::nearest_log(x, base).unwrap_or_else(|| nearest_log_with(x, base, LIMBS))
}

/// The same without the quick way, tried with so many limbs first: 2 or more.
fn nearest_log_with(x: f64, base: Option<f64>, mut limbs: usize) -> f64 {
    if x == 1.0 {
        return 0.0;
    }
    loop {
        let (log, of_base) = (Log::of(x, limbs), base.map(|base| Log::of(base, limbs)));
        let below = of_base.as_ref().is_some_and(|base| base.below) != log.below;
        let size = of_base.map_or_else(|| one(limbs), |base| base.size);
        // A logarithm that is not 0 is 2^-53 at least, so that 54 of the places behind the
        // point may be zeros, and what is left is off by a part of it. Two may be off.
        let sure = 64 * limbs - 54 - off_by(limbs) - 2;
        if let Some(nearest) = nearest_quotient(log.size, size, sure) {
            return if below { -nearest } else { nearest };
        }
        limbs *= 2;
    }
}

/// The natural logarithm of a number.
struct Log {
    /// Whether it is below 0.
    below: bool,
    size: Fixed,
}

impl Log {
    /// The logarithm of a number above 0. It is that of 2, as often as the number is
    /// halved to come near 1, and that of what is left. What is left is between the root
    /// of 1/2 and that of 2. So its logarithm is less than half of that of 2, and the two
    /// never take each other away.
    fn of(x: f64, limbs: usize) -> Self {
        const HIDDEN: u64 = 1 << 52;
        /// The root of 2 with 52 places behind the point. Which side a number near it is
        /// on does not matter.
        const ROOT: u64 = 0x0016_a09e_667f_3bcd;
        let bits = x.to_bits();
        let (mut part, mut halved) = (bits & (HIDDEN - 1), (bits >> 52) as i64 - 1075);
        if halved == -1075 {
            // A number too small for a hidden bit is shifted until it has one.
            let shift = part.leading_zeros() - 11;
            part <<= shift;
            halved += 1 - i64::from(shift);
        } else {
            part |= HIDDEN;
        }
        halved += 52;
        let mut whole = HIDDEN;
        if part > ROOT {
            whole *= 2;
            halved += 1;
        }
        let left = twice_atanh(part.abs_diff(whole), part + whole, limbs);
        let left_below = part < whole;
        if halved == 0 {
            return Self {
                below: left_below,
                size: left,
            };
        }
        let mut size = log_of_2(limbs);
        times(&mut size, halved.unsigned_abs());
        let below = halved < 0;
        if below == left_below {
            add(&mut size, &left);
        } else {
            take(&mut size, &left);
        }
        Self { below, size }
    }
}

fn log_of_2(limbs: usize) -> Fixed {
    if limbs == LIMBS {
        [&LOG_OF_2[..], &[0]].concat()
    } else {
        twice_atanh(1, 3, limbs)
    }
}

/// The size of a number that is not 0, as a whole number below 2^53 times 2 at a power.
fn parts(x: f64) -> (u64, i32) {
    const HIDDEN: u64 = 1 << 52;
    let bits = x.abs().to_bits();
    match (bits >> 52) as i32 {
        0 => (bits, -1074),
        exponent => (bits & (HIDDEN - 1) | HIDDEN, exponent - 1075),
    }
}

/// 2 at a power from -1074 to 1023.
fn two_to(power: i32) -> f64 {
    f64::from_bits(match power {
        -1022.. => ((power + 1023) as u64) << 52,
        _ => 1 << (power + 1074),
    })
}

/// `2 * atanh(n / d)`, which is the logarithm of `(d + n) / (d - n)`, for an `n / d` of no
/// more than 1/3.
fn twice_atanh(n: u64, d: u64, limbs: usize) -> Fixed {
    let mut z = one(limbs);
    times(&mut z, n);
    over(&mut z, d);
    let mut sum = odd_powers(z, limbs, false);
    times(&mut sum, 2);
    sum
}

/// The sum of z, z^3/3, z^5/5 and so on, which is `atanh(z)`, for a `z` of no more than 1/2.
/// Where every second part is taken away, it is `atan(z)`.
///
/// The powers get smaller with each step, and their highest limbs are 0 soon. Those are
/// left out from then on.
fn odd_powers(mut power: Fixed, limbs: usize, by_turns: bool) -> Fixed {
    let mut square = product(&power, &power, limbs);
    let mut sum = power.clone();
    trim(&mut power);
    trim(&mut square);
    let mut step = Fixed::new();
    for odd in (3..).step_by(2) {
        power = product(&power, &square, limbs);
        trim(&mut power);
        if power.is_empty() {
            break;
        }
        step.clone_from(&power);
        over(&mut step, odd);
        if by_turns && odd % 4 == 3 {
            take(&mut sum, &step);
        } else {
            add(&mut sum, &step);
        }
    }
    sum
}

/// Leaves out the highest limbs that are 0.
fn trim(number: &mut Fixed) {
    let held = number.iter().rposition(|limb| *limb != 0);
    number.truncate(held.map_or(0, |at| at + 1));
}

fn one(limbs: usize) -> Fixed {
    let mut one = vec![0; limbs + 1];
    one[limbs] = 1;
    one
}

/// The two halves of a number of 128 bits, the lower first.
fn halves(of: u128) -> (u64, u128) {
    (of as u64, of >> 64)
}

fn times(number: &mut Fixed, by: u64) {
    let mut carry = 0;
    for limb in number {
        (*limb, carry) = halves(u128::from(*limb) * u128::from(by) + carry);
    }
}

fn over(number: &mut Fixed, by: u64) {
    let mut left = 0;
    for limb in number.iter_mut().rev() {
        let whole = left << 64 | u128::from(*limb);
        *limb = (whole / u128::from(by)) as u64;
        left = whole % u128::from(by);
    }
}

/// Adds a number that may have fewer limbs. The sum has room in those of the first.
fn add(number: &mut Fixed, other: &Fixed) {
    let mut carry = 0;
    for (limb, other) in number.iter_mut().zip(other.iter().chain(iter::repeat(&0))) {
        (*limb, carry) = halves(u128::from(*limb) + u128::from(*other) + carry);
    }
}

/// Takes a number away from one that is not below it. It may have fewer limbs.
fn take(number: &mut Fixed, other: &Fixed) {
    let mut lent = false;
    for (limb, other) in number.iter_mut().zip(other.iter().chain(iter::repeat(&0))) {
        let (once, first) = limb.overflowing_sub(*other);
        let (twice, second) = once.overflowing_sub(u64::from(lent));
        (*limb, lent) = (twice, first || second);
    }
}

/// The product of two numbers with so many limbs behind the point, and what is behind
/// those of the product left out.
fn product(a: &Fixed, b: &Fixed, limbs: usize) -> Fixed {
    let mut out = vec![0; a.len() + b.len()];
    for (at, limb) in a.iter().enumerate() {
        let mut carry = 0;
        for (out, other) in out[at..].iter_mut().zip(b) {
            (*out, carry) =
                halves(u128::from(*limb) * u128::from(*other) + u128::from(*out) + carry);
        }
        out[at + b.len()] = carry as u64;
    }
    out.drain(..limbs.min(out.len()));
    out
}

/// Shifts a number up until its highest bit is set, and says by how much.
fn shift_up(number: &mut Fixed) -> i64 {
    let empty = number.iter().rev().take_while(|limb| **limb == 0).count();
    number.rotate_right(empty);
    let bits = number.last().map_or(0, |limb| limb.leading_zeros());
    if bits > 0 {
        let mut under = 0;
        for limb in number {
            let up = *limb << bits | under;
            under = *limb >> (64 - bits);
            *limb = up;
        }
    }
    64 * empty as i64 + i64::from(bits)
}

/// The `num` nearest to `a / b`, neither of them 0, where the first `sure` bits of the
/// quotient tell it: they are off by no more than two in the last place. The quotient is
/// neither too small nor too large for a `num` with all its bits.
fn nearest_quotient(mut a: Fixed, mut b: Fixed, sure: usize) -> Option<f64> {
    let mut exponent = shift_up(&mut b) - shift_up(&mut a);
    // One more limb, for the bit that goes out as what is left is doubled.
    a.push(0);
    b.push(0);
    let less = |a: &Fixed, b: &Fixed| a.iter().rev().lt(b.iter().rev());
    if less(&a, &b) {
        times(&mut a, 2);
        exponent -= 1;
    }
    let mut next = || {
        let bit = !less(&a, &b);
        if bit {
            take(&mut a, &b);
        }
        times(&mut a, 2);
        bit
    };
    let whole = (0..53).fold(0, |whole, _| whole << 1 | u64::from(next()));
    let up = next();
    // Just between two numbers, the bits behind are all 0 after a 1, or all 1 after a 0.
    // The last two may be wrong.
    if !(54..sure - 2).any(|_| next() == up) {
        return None;
    }
    let scale = f64::from_bits(((exponent - 52 + 1023) as u64) << 52);
    Some((whole + u64::from(up)) as f64 * scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numbers and bases of every size, those next to 1 and to the ends among them.
    fn inputs() -> Vec<(f64, Option<f64>)> {
        let sizes = [
            5e-324,
            f64::MIN_POSITIVE,
            0.5,
            1.0 - f64::EPSILON / 2.0,
            1.0 + f64::EPSILON,
            1.0 + 2.0 * f64::EPSILON,
            std::f64::consts::SQRT_2,
            2.0,
            8.0,
            10.0,
            1000.0,
            9_007_199_254_740_993_i64 as f64,
            f64::MAX,
        ];
        let bases = sizes.map(Some);
        let with = |x: f64| iter::once(None).chain(bases).map(move |base| (x, base));
        sizes.into_iter().flat_map(with).collect()
    }

    /// Held against another program, which worked them out to 130 digits in tens
    /// (`tests/logs.py`): numbers and bases of every size, those next to 1, those with a
    /// result that is a `num` as it is, and, as the 17th, the `num` whose natural logarithm
    /// is known to lie nearest to the middle between two.
    #[test]
    fn a_logarithm_is_the_num_that_is_nearest() {
        use crate::json::Json;
        let mut compared = 0;
        for line in include_str!("../../tests/logs.jsonl").lines() {
            let case = Json::read(line).expect(line);
            let of = |name: &str| match case.get(name) {
                Some(Json::Text(bits)) => Some(u64::from_str_radix(bits, 16).expect(line)),
                _ => None,
            };
            let x = f64::from_bits(of("x").expect(line));
            let base = of("base").map(f64::from_bits);
            for nearest in [nearest_log(x, base), nearest_log_with(x, base, LIMBS)] {
                assert_eq!(Some(nearest.to_bits()), of("log"), "{line}");
            }
            compared += 1;
        }
        assert_eq!(compared, 1598);
    }

    /// With fewer places it takes more rounds, and the same number comes out.
    #[test]
    fn the_places_that_are_tried_first_do_not_change_a_logarithm() {
        for (x, base) in inputs() {
            let nearest = nearest_log(x, base);
            for limbs in [2, 3, 4, 7, 12] {
                let other = nearest_log_with(x, base, limbs);
                assert_eq!(other.to_bits(), nearest.to_bits(), "{x} {base:?} {limbs}");
            }
        }
    }

    #[test]
    fn the_logarithm_of_2_is_the_one_that_is_worked_out() {
        // With one limb more, so that what the sum leaves out is not in these.
        let more = twice_atanh(1, 3, LIMBS + 1);
        assert_eq!(more[1..=LIMBS], LOG_OF_2);
    }

    /// As far off as [`off_by`] says, at the most: held against twice the places.
    #[test]
    fn a_logarithm_is_no_further_off_than_is_said() {
        for (x, _) in inputs() {
            for limbs in [2, 5, 9] {
                let (mut size, exact) = (Log::of(x, limbs).size, Log::of(x, 2 * limbs).size);
                let mut exact = exact[limbs..].to_vec();
                if size.iter().rev().lt(exact.iter().rev()) {
                    std::mem::swap(&mut size, &mut exact);
                }
                take(&mut size, &exact);
                let highest = size.iter().rposition(|limb| *limb != 0);
                let bits = highest.map_or(0, |at| 64 * at + size[at].ilog2() as usize + 1);
                assert!(bits < off_by(limbs), "{x} {limbs}: {bits} bits");
            }
        }
    }
}

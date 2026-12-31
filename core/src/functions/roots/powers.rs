//! `math.exp`, and `pow` where the result is a `num`: each gives the `num` that is nearest to
//! the exact result, and of two that are as near the one whose last bit is 0.
//!
//! A number at a power is *e* at the power times the logarithm of the number. It is worked out
//! as [`super`] works out a logarithm: with whole numbers, together with how far off it may
//! be, and again with twice the places where that leaves two `num`s open. [`quick`] tries
//! first with 128 bits.
//!
//! That ends for each result but one that is itself just between two `num`s, where no number
//! of places would tell. *e* at a power that is a fraction other than 0 is no fraction. A
//! number at a power may be just between two, and [`exact`] tells which are:
//!
//! - Say that `x` is `a * 2^e` with an odd `a`, and that the power is `m / 2^k` with an odd
//!   `m`, or a whole number.
//! - Where `a` is 1, the result is 2 at the power `e * m / 2^k`. If that is whole, the result
//!   has one bit, and if not, it is no fraction.
//! - Where `a` is 3 or more and the power is below 0, the result is 1 divided by an odd
//!   number other than 1, or no fraction. What lies between two `num`s ends after some bits,
//!   and neither of these does.
//! - Where `a` is 3 or more and the power is above 0, the result is a fraction only if both
//!   `a` and `2^e` have a root for `2^k`. The one of `a` is 3 or more too, so `k` is 5 at the
//!   most. The result is a whole power of that root, and 2 at another. An odd number of more
//!   than 54 bits is neither a `num` nor between two next to each other. So the whole power is
//!   34 at the most.

use super::{Fixed, LIMBS, Log, add, off_by, one, over, product, quick, shift_up, take, times};
use super::{log_of_2, parts, trim, two_to};

/// The `num` nearest to *e* at a power: infinite where it is past the range.
pub(super) fn exp(x: f64) -> f64 {
    if x == 0.0 {
        return 1.0;
    }
    quick::nearest_exp(x).unwrap_or_else(|| exp_with(x, LIMBS))
}

/// The `num` nearest to a number above 0 at a power: infinite where it is past the range.
pub(super) fn power(x: f64, power: f64) -> f64 {
    // The processor rounds each of these once, to the nearest `num`.
    let at_once = match power {
        0.0 => Some(1.0),
        1.0 => Some(x),
        2.0 => Some(x * x),
        0.5 => Some(x.sqrt()),
        -1.0 => Some(1.0 / x),
        _ => (x == 1.0).then_some(1.0),
    };
    if let Some(nearest) = at_once {
        return nearest;
    }
    quick::nearest_power(x, power)
        .or_else(|| exact(x, power))
        .unwrap_or_else(|| power_with(x, power, LIMBS))
}

/// [`exp`] without the quick way, tried with so many limbs first: 3 or more.
fn exp_with(x: f64, limbs: usize) -> f64 {
    let (part, exponent) = parts(x);
    if exponent + 64 - part.leading_zeros() as i32 <= -54 {
        // The two `num`s next to 1 are 2^-53 and 2^-52 away from it, and this is not half as
        // far.
        return 1.0;
    }
    more(limbs, |limbs| of_e(x, limbs).nearest(limbs))
}

/// [`power`] without the quick way, for a result that is not [`exact`].
fn power_with(x: f64, power: f64, limbs: usize) -> f64 {
    more(limbs, |limbs| of(x, power, limbs).nearest(limbs))
}

/// What is told with so many limbs, or with twice as many, and so on.
pub(super) fn more(mut limbs: usize, tell: impl Fn(usize) -> Option<f64>) -> f64 {
    loop {
        if let Some(nearest) = tell(limbs) {
            return nearest;
        }
        limbs *= 2;
    }
}

/// *e* at a power whose last bit is 2^-107 or more, so that three limbs hold it as it is.
pub(super) fn of_e(power: f64, limbs: usize) -> Power {
    let (part, exponent) = parts(power);
    Power {
        below: power < 0.0,
        size: scaled(one(limbs), part, exponent),
        off: 0,
    }
}

/// A number above 0 other than 1 at a power.
pub(super) fn of(x: f64, power: f64, limbs: usize) -> Power {
    let ((part, exponent), log) = (parts(power), Log::of(x, limbs));
    Power {
        below: log.below != (power < 0.0),
        // A logarithm is 2^-53 at the least, so the power is below 2^63 where this is below
        // 2^10.
        size: scaled(log.size, part, exponent),
        off: off_by(limbs) + 63,
    }
}

/// The power of *e* that a result is.
pub(super) struct Power {
    below: bool,
    /// `None` where it is 1,024 or more.
    size: Option<Fixed>,
    /// How far off its size is at the most, in units of its last place, as a power of 2.
    off: usize,
}

/// What *e* is at a power: a number whose highest bit is set, and is `2^h`.
pub(super) struct Raised {
    pub(super) bits: Fixed,
    pub(super) h: i32,
    /// How many of the bits are right, or are all off together by a carry.
    sure: usize,
}

impl Power {
    /// The `num` nearest to *e* at this power, where the limbs tell it.
    fn nearest(self, limbs: usize) -> Option<f64> {
        let past = if self.below { 0.0 } else { f64::INFINITY };
        self.raised(limbs)
            .map_or(Some(past), |raised| raised.nearest())
    }

    /// *e* at this power, or `None` for one of 1,024 or more.
    pub(super) fn raised(self, limbs: usize) -> Option<Raised> {
        /// How often the power is halved, for as many squares of the result.
        const HALVED: u32 = 8;
        let size = self.size?;
        // It is `h * log(2) + r` or `r - h * log(2)`, with an `r` from 0 up to a little more
        // than log(2). The two highest limbs tell `h`, off by a part of 2^-40.
        let about =
            (size[limbs] as f64 + size[limbs - 1] as f64 / 2_f64.powi(64)) / std::f64::consts::LN_2;
        let h = match self.below {
            true => (about + 1e-9).floor() + 1.0,
            false => (about - 1e-9).floor().max(0.0),
        };
        let mut twos = log_of_2(limbs);
        times(&mut twos, h as u64);
        let mut r = if self.below {
            twos.clone()
        } else {
            size.clone()
        };
        take(&mut r, if self.below { &size } else { &twos });
        over(&mut r, 1 << HALVED);
        trim(&mut r);
        // 1 + r + r^2/2! + r^3/3! and so on.
        let (mut sum, mut step) = (one(limbs), one(limbs));
        for at in 1.. {
            step = product(&step, &r, limbs);
            over(&mut step, at);
            trim(&mut step);
            if step.is_empty() {
                break;
            }
            add(&mut sum, &step);
        }
        for _ in 0..HALVED {
            sum = product(&sum, &sum, limbs);
            // It is below 4.
            sum.truncate(limbs + 1);
        }
        // `h` times the logarithm of 2 is off by less than 2^11 times what that is. Each step
        // of the sum is off by less than 2, and each square by twice as much of itself.
        let off = (self.off + 3).max(off_by(limbs) + 14).max(40);
        let up = shift_up(&mut sum);
        let h = if self.below { -(h as i32) } else { h as i32 };
        Some(Raised {
            bits: sum,
            h: h + 63 - up as i32,
            sure: 64 * limbs - off,
        })
    }
}

/// A number times `part * 2^exponent`, or `None` where that is 1,024 or more. The number is
/// below 2^10, and the part below 2^53.
pub(super) fn scaled(mut number: Fixed, part: u64, exponent: i32) -> Option<Fixed> {
    let limbs = number.len() - 1;
    times(&mut number, part);
    // Upwards bit by bit, for few bits are left, and downwards by many at once.
    for _ in 0..exponent {
        if number[limbs] >= 1024 {
            return None;
        }
        times(&mut number, 2);
    }
    let mut down = exponent.min(0).unsigned_abs();
    while down > 0 {
        let by = down.min(63);
        over(&mut number, 1 << by);
        down -= by;
    }
    (number[limbs] < 1024).then_some(number)
}

impl Raised {
    /// The nearest `num`, where the bits that are sure tell it.
    fn nearest(&self) -> Option<f64> {
        let Self { bits, h, sure } = self;
        if *h > 1023 {
            return Some(f64::INFINITY);
        }
        let bit = |at: usize| bits[bits.len() - 1 - at / 64] >> (63 - at % 64) & 1;
        // One below the normal numbers has fewer bits, down to none.
        let Ok(held) = usize::try_from((h + 1075).min(53)) else {
            // One just below half of the least number may be that half, or more.
            let is_sure = *h < -1076 || (0..*sure).any(|at| bit(at) == 0);
            return is_sure.then_some(0.0);
        };
        let whole = (0..held).fold(0, |whole, at| whole << 1 | bit(at));
        let up = bit(held);
        // Just between two numbers, the bits behind are all 0 after a 1, or all 1 after a 0.
        if !(held + 1..*sure).any(|at| bit(at) == up) {
            return None;
        }
        Some((whole + up) as f64 * two_to(h - held as i32 + 1))
    }
}

/// The `num` nearest to a number above 0 other than 1 at a power other than 0, where the
/// result ends after 54 bits or fewer. Of two that are as near it is the one whose last bit
/// is 0.
fn exact(x: f64, power: f64) -> Option<f64> {
    let odd = |of: f64| {
        let (part, exponent) = parts(of);
        let zeros = part.trailing_zeros();
        (part >> zeros, exponent + zeros as i32)
    };
    let ((mut a, e), (m, of_two)) = (odd(x), odd(power));
    // The power is `m * 2^whole / 2^halves`, and one of the two is 0.
    let (whole, halves) = (of_two.max(0), -of_two.min(0));
    if a == 1 {
        let of_two = i128::from(e) * i128::from(m);
        // More bits would leave the range, which the quick way has told.
        if halves > 11 || whole > 11 || of_two % (1 << halves) != 0 {
            return None;
        }
        let of_two = (of_two << whole >> halves) * if power < 0.0 { -1 } else { 1 };
        return Some(rounded(1, i32::try_from(of_two).ok()?));
    }
    if power < 0.0 || halves > 5 || whole > 5 || e % (1 << halves) != 0 {
        return None;
    }
    for _ in 0..halves {
        let root = a.isqrt();
        if root * root != a {
            return None;
        }
        a = root;
    }
    let of_a = m.checked_shl(whole as u32).filter(|of_a| *of_a <= 34)? as u32;
    let result = a.checked_pow(of_a).filter(|result| *result < 1 << 54)?;
    Some(rounded(result, (e >> halves) * of_a as i32))
}

/// `whole * 2^exponent` as the nearest `num`, for a whole number of 54 bits or fewer.
fn rounded(whole: u64, exponent: i32) -> f64 {
    let below = -1074 - exponent;
    if below <= 0 {
        // What is written as a `num` is rounded, and then doubled or halved as it is.
        return if exponent > 1023 {
            f64::INFINITY
        } else {
            whole as f64 * two_to(exponent)
        };
    }
    if below > 63 {
        return 0.0;
    }
    let (held, rest) = (whole >> below, whole & ((1 << below) - 1));
    let half = 1 << (below - 1);
    let up = rest > half || rest == half && held & 1 == 1;
    (held + u64::from(up)) as f64 * two_to(-1074)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::Json;

    /// The cases that another program worked out to 130 digits in tens, or with whole
    /// numbers of any size where a result lies just between two (`tests/powers.py`): the
    /// number, or nothing for *e*, its power, and the nearest.
    fn cases() -> Vec<(Option<f64>, f64, f64)> {
        let read = |line: &str| {
            let case = Json::read(line).expect(line);
            let of = |name: &str| match case.get(name) {
                Some(Json::Text(bits)) => {
                    let bits = u64::from_str_radix(bits, 16).expect(line);
                    Some(f64::from_bits(bits))
                }
                _ => None,
            };
            let power = of("power").expect(line);
            (of("x"), power, of("is").unwrap_or(f64::INFINITY))
        };
        let lines = include_str!("../../../tests/powers.jsonl").lines();
        lines.map(read).collect()
    }

    #[test]
    fn a_power_is_the_num_that_is_nearest() {
        let cases = cases();
        assert_eq!(cases.len(), 2664);
        for (x, by, nearest) in cases {
            let is = x.map_or_else(|| exp(by), |x| power(x, by));
            assert_eq!(is.to_bits(), nearest.to_bits(), "{x:?} {by:e}: {is:e}");
        }
    }

    /// Each way alone, with places of every number, gives the same.
    #[test]
    fn the_places_that_are_tried_first_do_not_change_a_power() {
        let (mut quick, mut between) = (0, 0);
        for (x, by, nearest) in cases() {
            let Some(x) = x else {
                for limbs in [3, 5, 8] {
                    assert_eq!(exp_with(by, limbs).to_bits(), nearest.to_bits(), "{by:e}");
                }
                continue;
            };
            quick += u32::from(quick::nearest_power(x, by).is_some());
            if let Some(exact) = exact(x, by) {
                assert_eq!(exact.to_bits(), nearest.to_bits(), "{x:e} {by:e}");
                if quick::nearest_power(x, by).is_none() {
                    between += 1;
                    // It lies just between two, which no number of places tells.
                    for limbs in [3, 5, 8] {
                        let told = of(x, by, limbs).nearest(limbs);
                        assert_eq!(told, None, "{x:e} {by:e} {limbs}");
                    }
                }
                continue;
            }
            for limbs in [3, 5, 8] {
                let is = power_with(x, by, limbs);
                assert_eq!(is.to_bits(), nearest.to_bits(), "{x:e} {by:e} {limbs}");
            }
        }
        assert_eq!((quick, between), (1413, 305));
    }

    #[test]
    fn a_power_that_ends_soon_is_told_from_one_that_does_not() {
        for (x, by, is) in [
            // 36 is 9 * 2^2, and both have a root. 18 is 9 * 2, and 2 has none.
            (36.0, 1.5, Some(216.0)),
            (18.0, 1.5, None),
            (12.0, 1.5, None),
            (81.0 * 16.0, 1.25, Some(7776.0)),
            (81.0 * 4.0, 1.25, None),
            // 3^34 has 54 bits, and the next has more. 5^24 has 56.
            (3.0, 33.0, Some(5559060566555523.0)),
            (3.0, 34.0, Some(16677181699666568.0)),
            (3.0, 35.0, None),
            (5.0, 24.0, None),
            (3.0, -2.0, None),
        ] {
            assert_eq!(exact(x, by), is, "{x} {by}");
        }
    }
}

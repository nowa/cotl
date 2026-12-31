//! The functions of numbers: `int`, `num`, `bool`, `round`, `floor`, `ceil`, `abs`,
//! `pow` and those of `bit`, and `text` where it writes a number in a base or with so many digits.

use super::given::Given;
use super::roots;
use crate::failure::{Failure, FailureCode, Fallible, Work};
use crate::ops;
use crate::time::Zone;
use crate::value::{Duration, Num, Value};
use std::num::IntErrorKind;

/// A number as a text writes it: digits, with a sign before them or not, and with a
/// point and digits, an exponent, or both after them or not.
struct Written<'a> {
    is_negative: bool,
    /// The digits before the point, of which there is one or more.
    before: &'a [u8],
    /// The digits after the point.
    after: &'a [u8],
    /// The exponent, which is 0 where none is written. One that is past the range of an `int`
    /// is the last number in it: no text has so many digits that this makes a difference.
    power: i64,
    /// Whether neither a point nor an exponent is written.
    is_plain: bool,
}

impl<'a> Written<'a> {
    /// Nothing where the text is anything else than a number.
    fn read(text: &'a str) -> Option<Self> {
        let bytes = text.as_bytes();
        let digits = |from: usize| {
            from + bytes[from..]
                .iter()
                .take_while(|byte| byte.is_ascii_digit())
                .count()
        };
        let start = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
        let mut at = digits(start);
        if at == start {
            return None;
        }
        let mut read = Self {
            is_negative: bytes[0] == b'-',
            before: &bytes[start..at],
            after: &[],
            power: 0,
            is_plain: true,
        };
        if bytes.get(at) == Some(&b'.') {
            let after = digits(at + 1);
            if after == at + 1 {
                return None;
            }
            read.after = &bytes[at + 1..after];
            (at, read.is_plain) = (after, false);
        }
        if matches!(bytes.get(at), Some(b'e' | b'E')) {
            let from = at + 1 + usize::from(matches!(bytes.get(at + 1), Some(b'+' | b'-')));
            let after = digits(from);
            if after == from {
                return None;
            }
            let last = match bytes[at + 1] {
                b'-' => i64::MIN,
                _ => i64::MAX,
            };
            read.power = text[at + 1..after].parse().unwrap_or(last);
            (at, read.is_plain) = (after, false);
        }
        (at == bytes.len()).then_some(read)
    }

    /// The number cut at its point, and whether that left nothing out. Nothing where an `int`
    /// does not hold it. It goes by the digits, since a `num` has not got all of them: from
    /// 2^52 on none of them is after the point, and from 2^53 on the last ones differ.
    fn cut(&self) -> Option<(i64, bool)> {
        let digits = || self.before.iter().chain(self.after).map(|byte| byte - b'0');
        let point = self.power.saturating_add(self.before.len() as i64);
        let kept = usize::try_from(point.max(0)).unwrap_or(usize::MAX);
        let mut size = 0_u64;
        for digit in digits().take(kept) {
            size = size.checked_mul(10)?.checked_add(digit.into())?;
        }
        if size > 0 {
            // The point stands behind digits that are not written, which are zeros. Twenty of
            // them are past the range of any number here.
            for _ in self.before.len() + self.after.len()..kept {
                size = size.checked_mul(10)?;
            }
        }
        let int = if self.is_negative {
            0_i64.checked_sub_unsigned(size)?
        } else {
            i64::try_from(size).ok()?
        };
        Some((int, digits().skip(kept).all(|digit| digit == 0)))
    }
}

/// The number that a text is. White space at its ends is not read, since the output of a
/// program ends with a line end.
pub(crate) fn read(text: &str) -> Option<Value> {
    let text = text.trim();
    let written = Written::read(text)?;
    if written.is_plain
        && let Ok(int) = text.parse::<i64>()
    {
        return Some(Value::Int(int));
    }
    // What a `num` cannot hold is read as a number without an end, and is not one.
    text.parse::<f64>().ok().and_then(Value::num)
}

/// The `int` that a text writes, where that is a whole number in the range of one: `4`, `-4`,
/// `2.0` and `1e3` are, and `1.9` is not. White space at its ends is not read.
#[must_use]
pub fn whole_number(text: &str) -> Option<i64> {
    let (int, is_whole) = Written::read(text.trim())?.cut()?;
    is_whole.then_some(int)
}

/// A `num` cut at its point, where an `int` holds it.
fn cut(num: f64) -> Option<i64> {
    let cut = num.trunc();
    (cut >= -(2f64.powi(63)) && cut < 2f64.powi(63)).then_some(cut as i64)
}

/// The base that a use names at a place, where it names one: from 2, to 36, whose
/// digits are the ten digits and the letters `a` to `z`.
pub(super) fn base(given: &Given<'_>, at: usize) -> Fallible<Option<u32>> {
    let Some(base) = given.may_int(at)? else {
        return Ok(None);
    };
    match u32::try_from(base) {
        Ok(base) if (2..=36).contains(&base) => Ok(Some(base)),
        _ => Err(given.fail(FailureCode::OutOfRange, "a base is from 2 to 36")),
    }
}

/// The failure of a value of a kind that a function does not take with an argument that
/// may be left out: with ``a `base` ``.
#[cold]
fn wrong_with(given: &Given<'_>, with: &str, takes: &str) -> Box<Failure> {
    crate::failure::wrong_kind(
        &[given.value(0)],
        format!(
            "`{}` with {with} takes {takes} as `x`, and this is {}",
            given.function.name,
            given.value(0).kind().with_article()
        ),
    )
}

/// An `int` from a text of the digits of a base, the letters in either case, with a
/// sign before them or not. White space at its ends is not read, as where the text is
/// read in tens.
fn read_in(given: &Given<'_>, base: u32, work: &mut Work) -> Fallible<Value> {
    let Value::Text(text) = given.value(0) else {
        return Err(wrong_with(given, "a `base`", "a text"));
    };
    work.through_text(text.len())?;
    i64::from_str_radix(text.as_str().trim(), base)
        .map(Value::Int)
        .map_err(|error| {
            let past = matches!(
                error.kind(),
                IntErrorKind::PosOverflow | IntErrorKind::NegOverflow
            );
            let message = if past {
                "the number of the text is past the range of an int"
            } else {
                "the text is no number in that base"
            };
            given.fail(FailureCode::BadInput, message)
        })
}

/// The digits of the greatest base, in their order: those of a base are the first of
/// them, as many as the base says.
const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";

/// The digits of a whole number in a base, the letters in lower case.
fn digits_in(mut left: u64, base: u32) -> String {
    let base = u64::from(base);
    let mut written = Vec::new();
    loop {
        written.push(char::from(DIGITS[(left % base) as usize]));
        left /= base;
        if left == 0 {
            break;
        }
    }
    written.into_iter().rev().collect()
}

/// The digits of a `num` before its point and after it, the fewest that are read back
/// as the same `num`: with one after the point where it is whole, and with no exponent.
fn all_digits(num: f64) -> (String, String) {
    let (digits, power) = ops::shortest(num.abs());
    let zeros = |count: usize| std::iter::repeat_n('0', count);
    let Ok(power) = usize::try_from(power) else {
        let after = zeros(power.unsigned_abs() as usize - 1).chain(digits.chars());
        return ("0".to_owned(), after.collect());
    };
    let before = digits.len().min(power + 1);
    let whole = digits[..before].chars().chain(zeros(power + 1 - before));
    let after = match &digits[before..] {
        "" => "0",
        after => after,
    };
    (whole.collect(), after.to_owned())
}

/// What `text` writes with a `base`, with `digits` or with `whole`, where it is given
/// one of them.
pub(super) fn written(given: &Given<'_>, work: &mut Work) -> Fallible<Option<String>> {
    let (base, digits, whole) = (base(given, 1)?, given.may_int(2)?, given.may_int(3)?);
    if base.is_none() && digits.is_none() && whole.is_none() {
        return Ok(None);
    }
    if base.is_some() && digits.is_some() {
        return Err(given.fail(FailureCode::BadArguments, BASE_AND_DIGITS));
    }
    let least = |count: Option<i64>, least: usize, message: &str| {
        let Some(count) = count else { return Ok(0) };
        match usize::try_from(count) {
            Ok(count) if count >= least => Ok(count),
            _ => Err(given.fail(FailureCode::OutOfRange, message)),
        }
    };
    let digits_after = least(digits, 0, "`digits` is 0 or more")?;
    let whole = least(whole, 1, "`whole` is 1 or more")?;
    let with = match (base, digits) {
        (Some(_), _) => "a `base`",
        (None, Some(_)) => "`digits`",
        (None, None) => "`whole`",
    };
    // The digits before the point and those after it, and how many zeros stand behind
    // them: as many as are asked for, and none of them is made yet.
    let (below, before, after) = match given.value(0) {
        Value::Int(int) => {
            let size = int.unsigned_abs();
            (*int < 0, digits_in(size, base.unwrap_or(10)), String::new())
        }
        _ if base.is_some() => return Err(wrong_with(given, with, "an int")),
        Value::Num(num) => {
            let num = num.get();
            let (before, after) = match digits {
                Some(_) => digits_at(num, digits_after),
                None => all_digits(num),
            };
            (num < 0.0, before, after)
        }
        _ => return Err(wrong_with(given, with, "a number")),
    };
    let sign = below && (before.bytes().chain(after.bytes())).any(|digit| digit != b'0');
    let zeros_before = whole.saturating_sub(before.len());
    let zeros_after = digits_after.saturating_sub(after.len());
    let point = !after.is_empty() || zeros_after > 0;
    let length = [
        usize::from(sign),
        zeros_before,
        before.len(),
        usize::from(point),
        after.len(),
        zeros_after,
    ];
    let length = length.into_iter().fold(0, usize::saturating_add);
    work.make_text(length)?;
    let mut written = String::with_capacity(length);
    if sign {
        written.push('-');
    }
    written.extend(std::iter::repeat_n('0', zeros_before));
    written.push_str(&before);
    if point {
        written.push('.');
    }
    written.push_str(&after);
    written.extend(std::iter::repeat_n('0', zeros_after));
    Ok(Some(written))
}

/// Why `text` takes no `base` and `digits` together.
pub(crate) const BASE_AND_DIGITS: &str =
    "`digits` are those after the point of a number in tens, and an int in a `base` has none";

pub(super) fn int(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    if let Some(base) = base(given, 1)? {
        return read_in(given, base, work);
    }
    let past = || {
        given.fail(
            FailureCode::OutOfRange,
            "the number is past the range of an int",
        )
    };
    match given.value(0) {
        Value::Int(int) => Ok(Value::Int(*int)),
        Value::Num(num) => cut(num.get()).map(Value::Int).ok_or_else(past),
        Value::Text(text) => {
            work.through_text(text.len())?;
            let bad = |why| given.fail(FailureCode::BadInput, why);
            let written = Written::read(text.as_str().trim());
            let written = written.ok_or_else(|| bad("the text is no number"))?;
            // A text whose number is past the range of an int is a text that is no int: what
            // was read is at fault, as where the text is no number.
            let cut = written.cut();
            cut.map(|(int, _)| Value::Int(int))
                .ok_or_else(|| bad("the number of the text is past the range of an int"))
        }
        _ => Err(given.wrong(0, "a number or a text")),
    }
}

pub(super) fn num(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    match given.value(0) {
        Value::Int(int) => Ok(Value::Num(Num::of(*int))),
        Value::Num(num) => Ok(Value::Num(*num)),
        Value::Text(text) => {
            work.through_text(text.len())?;
            match read(text.as_str()) {
                Some(Value::Int(int)) => Ok(Value::Num(Num::of(int))),
                Some(Value::Num(num)) => Ok(Value::Num(num)),
                _ => Err(given.fail(
                    FailureCode::BadInput,
                    "the text is no number that a num holds",
                )),
            }
        }
        _ => Err(given.wrong(0, "a number or a text")),
    }
}

pub(super) fn bool(given: &Given<'_>, _: &dyn Zone, _: &mut Work) -> Fallible<Value> {
    Ok(Value::bool(given.value(0).holds()))
}

/// The digits of a `num` without its sign and without its point, rounded to so many
/// after the point, or before it where the count is negative: fewer than the `num` has
/// there. A half goes up. It is done on the digits that the `num` has, all of them:
/// 2.675 is a little less than it is written, and is 2.67 at two digits. Nothing where
/// the count is before the first digit of the number.
fn kept(num: f64, digits: i64) -> Option<String> {
    // Every digit of the number, with nothing rounded.
    let written = format!("{:.*}", ops::digits_after_point(num), num.abs());
    let (before, after) = written.split_once('.').unwrap_or((&written, ""));
    let all: Vec<u8> = before.bytes().chain(after.bytes()).collect();
    let keep = usize::try_from(before.len() as i64 + digits).ok()?;
    let mut kept = all[..keep].to_vec();
    if all[keep] >= b'5' {
        // One more at the last digit that is kept, and on to the left past each 9.
        let mut at = kept.len();
        loop {
            if at == 0 {
                kept.insert(0, b'1');
                break;
            }
            at -= 1;
            if kept[at] == b'9' {
                kept[at] = b'0';
            } else {
                kept[at] += 1;
                break;
            }
        }
    }
    Some(String::from_utf8(kept).unwrap_or_default())
}

/// The digits of a `num` before its point, and those after it: so many of them, or all
/// that it has where they are fewer.
fn digits_at(num: f64, digits: usize) -> (String, String) {
    let has = ops::digits_after_point(num);
    if digits >= has {
        let written = format!("{:.*}", has, num.abs());
        let (before, after) = written.split_once('.').unwrap_or((&written, ""));
        return (before.to_owned(), after.to_owned());
    }
    let mut before = kept(num, digits as i64).unwrap_or_default();
    let after = before.split_off(before.len() - digits);
    (before, after)
}

/// A `num` rounded to so many digits after its point, or before it where the count is
/// negative. A half goes away from 0.
pub(crate) fn rounded(num: f64, digits: i64) -> f64 {
    if num == 0.0 || digits >= ops::digits_after_point(num) as i64 {
        return num;
    }
    let Some(kept) = kept(num, digits) else {
        return 0.0;
    };
    let sign = if num < 0.0 { "-" } else { "" };
    let written = format!(
        "{sign}{}e{}",
        if kept.is_empty() { "0" } else { &kept },
        -digits
    );
    written.parse().unwrap_or(f64::NAN)
}

/// An `int` rounded to so many digits before its end. A half goes away from 0.
fn rounded_int(int: i64, digits: u32) -> Option<i64> {
    let Some(unit) = 10i64.checked_pow(digits) else {
        return Some(0);
    };
    let (whole, rest) = (int / unit, int % unit);
    // Twice the rest does not pass an `int` as its size does: the rest is below 10^18.
    let up = rest.unsigned_abs() * 2 >= unit.unsigned_abs();
    let whole = if up { whole + int.signum() } else { whole };
    whole.checked_mul(unit)
}

/// A number rounded: to the nearest whole number, as an `int`, or with `digits` to so
/// many digits after its point, as what it was.
pub(super) fn round(given: &Given<'_>, _: &dyn Zone, _: &mut Work) -> Fallible<Value> {
    let past = || {
        given.fail(
            FailureCode::OutOfRange,
            "the rounded number is past the range of its kind",
        )
    };
    let digits = given.may_int(1)?;
    match (given.value(0), digits) {
        (Value::Int(int), None) => Ok(Value::Int(*int)),
        (Value::Int(int), Some(digits)) if digits >= 0 => Ok(Value::Int(*int)),
        (Value::Int(int), Some(digits)) => {
            let digits = u32::try_from(digits.unsigned_abs()).unwrap_or(u32::MAX);
            rounded_int(*int, digits).map(Value::Int).ok_or_else(past)
        }
        (Value::Num(num), None) => cut(num.get().round()).map(Value::Int).ok_or_else(past),
        (Value::Num(num), Some(digits)) => Value::num(rounded(num.get(), digits)).ok_or_else(past),
        _ => Err(given.wrong(0, "a number")),
    }
}

/// A number as a whole number, as an `int`: itself where it is one, and else what
/// `whole` makes of a `num`.
fn whole(given: &Given<'_>, whole: fn(f64) -> f64) -> Fallible<Value> {
    let past = || {
        given.fail(
            FailureCode::OutOfRange,
            "the whole number is past the range of an int",
        )
    };
    match given.value(0) {
        Value::Int(int) => Ok(Value::Int(*int)),
        Value::Num(num) => cut(whole(num.get())).map(Value::Int).ok_or_else(past),
        _ => Err(given.wrong(0, "a number")),
    }
}

pub(super) fn floor(given: &Given<'_>, _: &dyn Zone, _: &mut Work) -> Fallible<Value> {
    whole(given, |num| {
        // Below this every number with a part behind the point is held, and an int that is
        // cut is one that a `num` holds: what a processor does at once.
        const WHOLE: f64 = 4_503_599_627_370_496.0;
        if num.abs() < WHOLE {
            let cut = num as i64 as f64;
            if cut > num { cut - 1.0 } else { cut }
        } else {
            num.floor()
        }
    })
}

pub(super) fn ceil(given: &Given<'_>, _: &dyn Zone, _: &mut Work) -> Fallible<Value> {
    whole(given, f64::ceil)
}

pub(super) fn abs(given: &Given<'_>, _: &dyn Zone, _: &mut Work) -> Fallible<Value> {
    let past = || {
        given.fail(
            FailureCode::OutOfRange,
            "the least int has no int without its sign",
        )
    };
    match given.value(0) {
        Value::Int(int) => int.checked_abs().map(Value::Int).ok_or_else(past),
        Value::Num(num) => Ok(Value::Num(num.abs())),
        Value::Duration(duration) => duration
            .0
            .checked_abs()
            .map(|micros| Value::Duration(Duration(micros)))
            .ok_or_else(past),
        _ => Err(given.wrong(0, "a number or a duration")),
    }
}

/// An `int` at a power that is not below 0, where an `int` holds it.
fn int_at(base: i64, power: u64) -> Option<i64> {
    match (base, u32::try_from(power)) {
        (_, Ok(power)) => base.checked_pow(power),
        // At a power that great, the three that stay what they are, but for the sign
        // of the one below 0.
        (0 | 1, _) => Some(base),
        (-1, _) => Some(if power.is_multiple_of(2) { 1 } else { -1 }),
        _ => None,
    }
}

/// A number at a power. An `int` at a whole power that is written as one and is not below 0
/// is an `int`. Everything else is the nearest `num`, for the numbers as `num`s.
pub(super) fn pow(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let past = || {
        given.fail(
            FailureCode::OutOfRange,
            "the power is past the range of its kind",
        )
    };
    if let (Value::Int(x), Value::Int(power @ 0..)) = (given.value(0), given.value(1)) {
        return int_at(*x, power.unsigned_abs())
            .map(Value::Int)
            .ok_or_else(past);
    }
    let (x, power) = (given.num(0)?, given.num(1)?);
    work.count(roots::LOG_UNITS)?;
    if x == 0.0 && power < 0.0 {
        let message = "0 has no power below 0, which divides by it";
        return Err(given.fail(FailureCode::OutOfRange, message));
    }
    if x < 0.0 && power.fract() != 0.0 {
        let message = "a number below 0 has no power that is not whole";
        return Err(given.fail(FailureCode::OutOfRange, message));
    }
    Value::num(roots::power(x, power)).ok_or_else(past)
}

/// Two numbers, bit by bit.
fn bits(given: &Given<'_>, of: fn(i64, i64) -> i64) -> Fallible<Value> {
    Ok(Value::Int(of(given.int(0)?, given.int(1)?)))
}

pub(super) fn bit_and(given: &Given<'_>, _: &dyn Zone, _: &mut Work) -> Fallible<Value> {
    bits(given, |x, with| x & with)
}

pub(super) fn bit_or(given: &Given<'_>, _: &dyn Zone, _: &mut Work) -> Fallible<Value> {
    bits(given, |x, with| x | with)
}

pub(super) fn bit_xor(given: &Given<'_>, _: &dyn Zone, _: &mut Work) -> Fallible<Value> {
    bits(given, |x, with| x ^ with)
}

pub(super) fn bit_not(given: &Given<'_>, _: &dyn Zone, _: &mut Work) -> Fallible<Value> {
    Ok(Value::Int(!given.int(0)?))
}

/// How many places the bits of a number go: fewer than it has.
fn places(given: &Given<'_>) -> Fallible<u32> {
    match given.int(1)? {
        places @ 0..=63 => Ok(places as u32),
        _ => Err(given.fail(
            FailureCode::OutOfRange,
            "an int has 64 bits, and `places` is from 0 to 63",
        )),
    }
}

/// A number with its bits so many places higher and zeros behind them. The 64 bits are
/// moved as they are: one that goes past the highest is gone, and it is no failure.
pub(super) fn bit_left(given: &Given<'_>, _: &dyn Zone, _: &mut Work) -> Fallible<Value> {
    Ok(Value::Int(given.int(0)? << places(given)?))
}

/// A number with its bits so many places lower, and its sign as it was.
pub(super) fn bit_right(given: &Given<'_>, _: &dyn Zone, _: &mut Work) -> Fallible<Value> {
    Ok(Value::Int(given.int(0)? >> places(given)?))
}

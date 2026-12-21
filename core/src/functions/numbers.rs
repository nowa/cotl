//! The functions of numbers: `int`, `num`, `bool`, `round` and `abs`.

use super::given::Given;
use crate::failure::{FailureCode, Fallible, Work};
use crate::ops;
use crate::time::Zone;
use crate::value::{Duration, Num, Value};

/// A number as a text writes it: digits, with a sign before them or not, and with a
/// point and digits, an exponent, or both after them or not. White space at its ends
/// is not read, since the output of a program ends with a line end.
pub(crate) fn read(text: &str) -> Option<Value> {
    let text = text.trim();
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
    let mut whole = true;
    if bytes.get(at) == Some(&b'.') {
        let after = digits(at + 1);
        if after == at + 1 {
            return None;
        }
        (at, whole) = (after, false);
    }
    if matches!(bytes.get(at), Some(b'e' | b'E')) {
        let from = at + 1 + usize::from(matches!(bytes.get(at + 1), Some(b'+' | b'-')));
        let after = digits(from);
        if after == from {
            return None;
        }
        (at, whole) = (after, false);
    }
    if at != bytes.len() {
        return None;
    }
    if whole && let Ok(int) = text.parse::<i64>() {
        return Some(Value::Int(int));
    }
    // What a `num` cannot hold is read as a number without an end, and is not one.
    text.parse::<f64>().ok().and_then(Value::num)
}

/// A `num` cut at its point, where an `int` holds it.
fn cut(num: f64) -> Option<i64> {
    let cut = num.trunc();
    (cut >= -(2f64.powi(63)) && cut < 2f64.powi(63)).then_some(cut as i64)
}

pub(super) fn int(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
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
            work.through_text(text.bytes())?;
            match read(text.as_str()) {
                Some(Value::Int(int)) => Ok(Value::Int(int)),
                // A text whose number is past the range of an int is a text that is no
                // int: what was read is at fault, as where the text is no number.
                Some(Value::Num(num)) => cut(num.get()).map(Value::Int).ok_or_else(|| {
                    given.fail(
                        FailureCode::BadInput,
                        "the number of the text is past the range of an int",
                    )
                }),
                _ => Err(given.fail(FailureCode::BadInput, "the text is no number")),
            }
        }
        _ => Err(given.wrong(0, "a number or a text")),
    }
}

pub(super) fn num(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    match given.value(0) {
        Value::Int(int) => Ok(Value::Num(Num::of(*int))),
        Value::Num(num) => Ok(Value::Num(*num)),
        Value::Text(text) => {
            work.through_text(text.bytes())?;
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

/// A `num` rounded to so many digits after its point, or before it where the count is
/// negative. A half goes away from 0. It is done on the digits that the `num` has, all
/// of them: 2.675 is a little less than it is written, and is 2.67 at two digits.
pub(crate) fn rounded(num: f64, digits: i64) -> f64 {
    let after_point = ops::digits_after_point(num);
    if num == 0.0 || digits >= after_point as i64 {
        return num;
    }
    // Every digit of the number, with nothing rounded.
    let written = format!("{:.*}", after_point, num.abs());
    let (before, after) = written.split_once('.').unwrap_or((&written, ""));
    let all: Vec<u8> = before.bytes().chain(after.bytes()).collect();
    let Some(keep) = usize::try_from(before.len() as i64 + digits).ok() else {
        return 0.0;
    };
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
    let kept = String::from_utf8(kept).unwrap_or_default();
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

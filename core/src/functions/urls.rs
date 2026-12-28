//! The functions of one part of an address: `url.encode` and `url.decode`.
//!
//! What RFC 3986 calls unreserved stands as it is, and every other byte of the UTF-8 is
//! `%` and two digits. A `+` is nothing but itself: only the text of a form has it for a
//! space, and nothing in the text says that it is of one.

use super::given::Given;
use crate::failure::{FailureCode, Fallible, Work};
use crate::time::Zone;
use crate::value::Value;

const DIGITS: &[u8; 16] = b"0123456789ABCDEF";

/// The four bits that a hexadecimal digit says, in either case.
fn bits(digit: u8) -> Option<u8> {
    match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'a'..=b'f' => Some(digit - b'a' + 10),
        b'A'..=b'F' => Some(digit - b'A' + 10),
        _ => None,
    }
}

/// Whether a byte stands in a part of an address as it is.
fn stands(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~')
}

pub(super) fn encode(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let text = given.text(0)?;
    work.through_text(text.len())?;
    let bytes = text.as_str().bytes();
    let written = bytes.clone().filter(|byte| !stands(*byte)).count();
    work.make_text(text.len() + 2 * written)?;
    let mut out = String::with_capacity(text.len() + 2 * written);
    for byte in bytes {
        if stands(byte) {
            out.push(char::from(byte));
        } else {
            out.push('%');
            out.push(char::from(DIGITS[usize::from(byte >> 4)]));
            out.push(char::from(DIGITS[usize::from(byte & 15)]));
        }
    }
    Ok(Value::text(out))
}

pub(super) fn decode(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let text = given.text(0)?;
    work.through_text(text.len())?;
    let text = text.as_str();
    let written = text.bytes().filter(|byte| *byte == b'%').count();
    // Each `%` that is read stands for three bytes, and one that is not fails.
    work.make_text(text.len().saturating_sub(2 * written))?;
    let mut out = Vec::with_capacity(text.len().saturating_sub(2 * written));
    let mut rest = text.as_bytes();
    while let [byte, behind @ ..] = rest {
        if *byte != b'%' {
            out.push(*byte);
            rest = behind;
            continue;
        }
        let digit = |at: usize| behind.get(at).copied().and_then(bits);
        let (Some(high), Some(low)) = (digit(0), digit(1)) else {
            let before = text.len() - rest.len();
            let place = text[..before].chars().count() + 1;
            let message = format!("no two hexadecimal digits follow the `%` at character {place}");
            return Err(given.fail(FailureCode::BadInput, &message));
        };
        out.push(high << 4 | low);
        rest = &behind[2..];
    }
    String::from_utf8(out).map(Value::text).map_err(|_| {
        let message = "the bytes that the text stands for are not UTF-8";
        given.fail(FailureCode::BadInput, message)
    })
}

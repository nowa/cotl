//! The functions of bytes: `utf8`, `hex`, `base64`, `hash` and `bytes`, and what `split`,
//! `join` and `slice` do with bytes.

use super::given::{Given, push};
use super::{PART_COUNT, PART_FROM, PARTS, UNPACKED};
use crate::bytes::{Bytes, SHORT, Sought};
use crate::failure::{Failure, FailureCode, Fallible, Work};
use crate::sha256::{HmacSha256, Sha256};
use crate::time::Zone;
use crate::unpack::{Error, Format, Unread, unpacks};
use crate::value::{List, Value};

const HEX: &[u8; 16] = b"0123456789abcdef";

/// The characters of base64, and those of an address.
static DIGITS: [[u8; 64]; 2] = [
    *b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/",
    *b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_",
];
/// What a byte stands for in each of the two.
static VALUES: [[u8; 256]; 2] = [values(&DIGITS[0]), values(&DIGITS[1])];
/// What stands for none: it has a bit that no value has.
const NO_DIGIT: u8 = 0x80;

const fn values(digits: &[u8; 64]) -> [u8; 256] {
    let mut values = [NO_DIGIT; 256];
    let mut value = 0;
    while value < 64 {
        values[digits[value] as usize] = value as u8;
        value += 1;
    }
    values
}

/// What `order` may say.
pub(super) const ORDERS: [&str; 2] = ["big", "little"];
/// What `invalid` may say.
pub(super) const INVALID: [&str; 2] = ["fail", "replace"];

/// The four bits that a hexadecimal digit says, in either case.
pub(crate) fn bits(digit: u8) -> Option<u8> {
    match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'a'..=b'f' => Some(digit - b'a' + 10),
        b'A'..=b'F' => Some(digit - b'A' + 10),
        _ => None,
    }
}

/// Which of the words of a parameter was given, or the first where it was left out and may be.
fn word(given: &Given<'_>, at: usize, words: [&str; 2]) -> Fallible<usize> {
    if given.function.params[at].optional && matches!(given.value(at), Value::None) {
        return Ok(0);
    }
    let word = given.text(at)?;
    let found = words.iter().position(|one| *one == word.as_str());
    found.ok_or_else(|| {
        let param = given.function.params[at].name;
        let message = format!("`{param}` is \"{}\" or \"{}\"", words[0], words[1]);
        given.fail(FailureCode::BadInput, &message)
    })
}

pub(super) fn from_text(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let text = given.text(0)?;
    work.make_text(text.len())?;
    Ok(Value::bytes(text.as_str()))
}

pub(super) fn to_text(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let (bytes, replaces) = (given.bytes(0)?, word(given, 1, INVALID)? == 1);
    work.make_text(bytes.len())?;
    let bytes = bytes.reading();
    if replaces {
        let text = String::from_utf8_lossy(&bytes);
        // U+FFFD may be longer than what it stands for.
        work.text_fits(text.len())?;
        return Ok(Value::text(text));
    }
    match std::str::from_utf8(&bytes) {
        Ok(text) => Ok(Value::text(text)),
        Err(error) => {
            let message = format!(
                "the bytes are no UTF-8 from place {} on",
                error.valid_up_to()
            );
            Err(given.fail(FailureCode::BadInput, &message))
        }
    }
}

pub(super) fn to_hex(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let bytes = given.bytes(0)?;
    work.make_text(bytes.len().saturating_mul(2))?;
    let mut out = String::with_capacity(2 * bytes.len());
    write_hex(&bytes.reading(), &mut out);
    Ok(Value::text(out))
}

/// Writes bytes in hexadecimal digits, in lower case.
pub(crate) fn write_hex(bytes: &[u8], out: &mut String) {
    for byte in bytes {
        out.push(char::from(HEX[usize::from(byte >> 4)]));
        out.push(char::from(HEX[usize::from(byte & 15)]));
    }
}

pub(super) fn from_hex(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let text = given.text(0)?;
    work.make_text(text.len())?;
    let digits = text.as_str().as_bytes();
    let mut out = Vec::with_capacity(digits.len() / 2);
    for (at, pair) in digits.chunks(2).enumerate() {
        let read = |digit: usize| pair.get(digit).copied().and_then(bits);
        let wrong = match (read(0), read(1)) {
            (Some(high), Some(low)) => {
                out.push(high << 4 | low);
                continue;
            }
            (Some(_), None) if pair.len() == 1 => {
                let message = "a byte is two hexadecimal digits, and the last has one";
                return Err(given.fail(FailureCode::BadInput, message));
            }
            (None, _) => 2 * at,
            (Some(_), None) => 2 * at + 1,
        };
        // What stands before it are digits, a byte each.
        let message = format!("character {} is no hexadecimal digit", wrong + 1);
        return Err(given.fail(FailureCode::BadInput, &message));
    }
    Ok(Value::bytes(out))
}

/// How long the text of so many bytes is in base64, with its `=`.
pub(crate) const fn base64_length(bytes: usize) -> usize {
    bytes.div_ceil(3).saturating_mul(4)
}

/// Writes bytes in base64, with `+`, `/` and `=`, or with `-`, `_` and no `=` for an address.
pub(crate) fn write_base64(bytes: &[u8], for_url: bool, out: &mut String) {
    let digits = &DIGITS[usize::from(for_url)];
    let four = |three: [u8; 3]| {
        let all = u32::from_be_bytes([0, three[0], three[1], three[2]]);
        [18, 12, 6, 0].map(|by| digits[(all >> by & 63) as usize])
    };
    let mut push = |text: &[u8]| out.push_str(std::str::from_utf8(text).unwrap_or_default());
    // So many at a time, since a text takes each piece that it is given for itself.
    let (pieces, behind) = bytes.as_chunks::<48>();
    for piece in pieces {
        let mut text = [0; 64];
        for (three, to) in piece.as_chunks().0.iter().zip(text.as_chunks_mut().0) {
            *to = four(*three);
        }
        push(&text);
    }
    let (whole, rest) = behind.as_chunks();
    for three in whole {
        push(&four(*three));
    }
    // One byte takes two characters, and two take three.
    let mut last = [0; 3];
    last[..rest.len()].copy_from_slice(rest);
    let text = four(last);
    match rest.len() {
        0 => {}
        bytes if for_url => push(&text[..=bytes]),
        1 => push(&[text[0], text[1], b'=', b'=']),
        _ => push(&[text[0], text[1], text[2], b'=']),
    }
}

/// Why a text is no base64.
pub(crate) enum NoBase64 {
    /// The byte at which a character stands that is none of it.
    Character(usize),
    /// The `=` at its end are not those that belong to it, or it makes no whole bytes.
    Length,
    /// The last character has bits that are of no byte.
    Bits,
}

/// The bytes that a text says in base64. There is one text for any bytes, so one that says
/// them in another way is none: a signature that has several writings could come twice.
pub(crate) fn read_base64(text: &str, for_url: bool) -> Result<Vec<u8>, NoBase64> {
    let digits = text.trim_end_matches('=').as_bytes();
    let ends = text.len() - digits.len();
    let values = &VALUES[usize::from(for_url)];
    let (whole, rest) = digits.as_chunks::<4>();
    let mut out = Vec::with_capacity(whole.len() * 3 + 2);
    out.resize(whole.len() * 3, 0);
    let mut seen = 0;
    for (four, to) in whole.iter().zip(out.as_chunks_mut::<3>().0) {
        let [a, b, c, d] = four.map(|digit| values[usize::from(digit)]);
        seen |= a | b | c | d;
        *to = [a << 2 | b >> 4, b << 4 | c >> 2, c << 6 | d];
    }
    let mut held = 0;
    for digit in rest {
        let value = values[usize::from(*digit)];
        seen |= value;
        held = held << 6 | u32::from(value);
    }
    if seen & NO_DIGIT != 0 {
        let is_none = |digit: &u8| values[usize::from(*digit)] == NO_DIGIT;
        let at = digits.iter().position(is_none);
        return Err(NoBase64::Character(at.unwrap_or_default()));
    }
    let count = rest.len();
    let belong = [0, 3, 2, 1][count];
    if count == 1 || (ends != belong && !(for_url && ends == 0)) {
        return Err(NoBase64::Length);
    }
    // Two characters are 12 bits, of which 8 are a byte; three are 18, of which 16 are two.
    let over = [0, 0, 4, 2][count];
    if held & ((1 << over) - 1) != 0 {
        return Err(NoBase64::Bits);
    }
    match count {
        2 => out.push((held >> 4) as u8),
        3 => out.extend_from_slice(&((held >> 2) as u16).to_be_bytes()),
        _ => {}
    }
    Ok(out)
}

pub(super) fn to_base64(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let (bytes, for_url) = (given.bytes(0)?, given.may_bool(1)?);
    let length = base64_length(bytes.len());
    work.make_text(length)?;
    let mut out = String::with_capacity(length);
    write_base64(&bytes.reading(), for_url, &mut out);
    Ok(Value::text(out))
}

pub(super) fn from_base64(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let (text, for_url) = (given.text(0)?, given.may_bool(1)?);
    work.make_text(text.len())?;
    let text = text.as_str();
    read_base64(text, for_url).map(Value::bytes).map_err(|why| {
        let message = match why {
            NoBase64::Character(at) => {
                let other = match text.as_bytes()[at] {
                    b'-' | b'_' => ", and is one with `url=true`",
                    b'+' | b'/' => ", and is one without `url=true`",
                    _ => "",
                };
                // What stands before it are characters of base64, a byte each.
                format!("character {} is no character of base64 here{other}", at + 1)
            }
            NoBase64::Length if for_url => {
                "the characters make no whole bytes, or some of the `=` at the end are missing"
                    .to_owned()
            }
            NoBase64::Length => {
                "the characters make no whole bytes with the `=` at the end".to_owned()
            }
            NoBase64::Bits => "the last character has bits that are of no byte".to_owned(),
        };
        given.fail(FailureCode::BadInput, &message)
    })
}

pub(super) fn from_gzip(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    unpacked(Format::Gzip, given, work)
}

pub(super) fn from_zlib(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    unpacked(Format::Zlib, given, work)
}

pub(super) fn from_zstd(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    unpacked(Format::Zstd, given, work)
}

/// The bytes that were compressed: no more than a value may have, which is a limit, and no more
/// than `most`, which is a matter of the data.
fn unpacked(format: Format, given: &Given<'_>, work: &mut Work) -> Fallible<Value> {
    let (bytes, most) = (given.bytes(0)?, given.may_int(1)?);
    if most.is_some_and(|most| most < UNPACKED.number) {
        return Err(given.fail(FailureCode::BadInput, UNPACKED.why));
    }
    let largest = work.most_text();
    let asked = most.and_then(|most| usize::try_from(most).ok());
    let within = asked.map_or(largest, |asked| asked.min(largest));
    let why = match unpacks(format, &bytes.reading(), within, work) {
        Ok(bytes) => return Ok(Value::bytes(bytes)),
        Err(Unread::Work(failure)) => return Err(failure),
        Err(Unread::Data(why)) => why,
    };
    let (name, _) = given.function.name.split_once('.').unwrap_or_default();
    let message = match why {
        Error::Most if asked.is_none_or(|asked| asked > largest) => {
            return Err(work.gives_too_much());
        }
        Error::Most => {
            let s = if within == 1 { "" } else { "s" };
            let message = format!("the data gives more than {within} byte{s}, which is `most`");
            return Err(given.fail(FailureCode::OutOfRange, &message));
        }
        Error::NotOne => format!("the data does not begin as {name} does"),
        Error::Truncated => "the data breaks off before its end".to_owned(),
        Error::Behind => "the data has something else behind its end".to_owned(),
        Error::Dictionary => "the data needs a dictionary, and there is none".to_owned(),
        Error::Window => "the data needs a window of more than 8 MiB".to_owned(),
        Error::Malformed(rule) => format!("the data breaks a rule of {name}: {rule}"),
        Error::Checksum => "the data gives something else than its checksum says".to_owned(),
        Error::Work => "the work was ended".to_owned(),
    };
    Err(given.fail(FailureCode::BadInput, &message))
}

/// How many blocks of 64 bytes SHA-256 goes through for so many bytes: a byte and the count
/// of the bits come behind them.
const fn blocks(bytes: usize) -> u64 {
    (bytes as u64 + 8) / 64 + 1
}

/// What a block counts.
const OF_A_BLOCK: u64 = 4;

pub(super) fn sha256(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let bytes = given.bytes(0)?;
    work.count(OF_A_BLOCK * blocks(bytes.len()))?;
    let mut hash = Sha256::new();
    hash.take(&bytes.reading());
    Ok(Value::bytes(hash.end()))
}

/// HMAC with SHA-256, as RFC 2104 has it.
pub(super) fn hmac_sha256(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let (bytes, key) = (given.bytes(0)?, given.bytes(1)?);
    let of_key = if key.len() > 64 { blocks(key.len()) } else { 0 };
    // The two hashes: a block of the key before the bytes, and one before the first hash.
    let all = of_key + blocks(64 + bytes.len()) + blocks(64 + 32);
    work.count(OF_A_BLOCK * all)?;
    let mut signature = HmacSha256::new(&key.reading());
    signature.take(&bytes.reading());
    Ok(Value::bytes(signature.end()))
}

/// Whether two rows of bytes are the same, in a time that depends on how long they are and
/// on nothing else.
pub(super) fn same(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let (a, b) = (given.bytes(0)?, given.bytes(1)?);
    work.through_text(a.len().min(b.len()))?;
    if a.len() != b.len() {
        return Ok(Value::bool(false));
    }
    let (a, b) = (a.reading(), b.reading());
    let differ = a.iter().zip(&*b).fold(0, |differ, (a, b)| differ | (a ^ b));
    // What the compiler knows nothing of, it cannot stop at.
    Ok(Value::bool(std::hint::black_box(differ) == 0))
}

pub(super) fn to_list(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let bytes = given.bytes(0)?;
    work.make_list(bytes.len())?;
    let read = bytes.reading();
    let ints = read.iter().map(|byte| Value::Int((*byte).into()));
    Ok(Value::list(ints.collect()))
}

pub(super) fn from_list(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let list = given.list(0)?;
    work.text_fits(list.len())?;
    work.count(list.len() as u64)?;
    let mut out = Vec::with_capacity(list.len());
    for (at, element) in list.iter().enumerate() {
        let Value::Int(int) = element else {
            let kind = element.kind().with_article();
            let message = format!("a byte is an int, and the element at {at} is {kind}");
            return Err(given.fail(FailureCode::WrongKind, &message));
        };
        let Ok(byte) = u8::try_from(*int) else {
            let message = format!("a byte is from 0 to 255, and the element at {at} is {int}");
            return Err(given.fail(FailureCode::OutOfRange, &message));
        };
        out.push(byte);
    }
    Ok(Value::bytes(out))
}

/// The failure of a number of bytes that make no int.
fn no_size(given: &Given<'_>, size: i64) -> Box<Failure> {
    let message = format!("an int is of 1 to 8 bytes, and these are {size}");
    given.fail(FailureCode::OutOfRange, &message)
}

pub(super) fn to_int(given: &Given<'_>, _: &dyn Zone, _: &mut Work) -> Fallible<Value> {
    let (bytes, signed) = (given.bytes(0)?, given.may_bool(2)?);
    let is_little = word(given, 1, ORDERS)? == 1;
    let size = bytes.len();
    if !(1..=8).contains(&size) {
        return Err(no_size(given, i64::try_from(size).unwrap_or(i64::MAX)));
    }
    let read = bytes.reading();
    let (mut whole, mut at) = (0u64, 0);
    while at < size {
        let byte = if is_little {
            read[size - 1 - at]
        } else {
            read[at]
        };
        whole = whole << 8 | u64::from(byte);
        at += 1;
    }
    let past = 64 - 8 * size as u32;
    if signed {
        // The highest bit of the bytes goes to the highest place, and is spread from there.
        return Ok(Value::Int(((whole << past) as i64) >> past));
    }
    i64::try_from(whole).map(Value::Int).map_err(|_| {
        let message = format!("{whole} is past the range of an int");
        given.fail(FailureCode::OutOfRange, &message)
    })
}

pub(super) fn from_int(given: &Given<'_>, _: &dyn Zone, _: &mut Work) -> Fallible<Value> {
    let (int, size) = (given.int(0)?, given.int(1)?);
    let signed = given.may_bool(3)?;
    let is_little = word(given, 2, ORDERS)? == 1;
    if !(1..=8).contains(&size) {
        return Err(no_size(given, size));
    }
    let past = 64 - 8 * size as u32;
    let fits = if signed {
        (int << past) >> past == int
    } else {
        int >= 0 && ((int as u64) << past) >> past == int as u64
    };
    if !fits {
        let of = if size == 1 { "byte does" } else { "bytes do" };
        let sign = if signed { "with" } else { "without" };
        let message = format!("{size} {of} not hold {int} {sign} a sign");
        return Err(given.fail(FailureCode::OutOfRange, &message));
    }
    let size = size as usize;
    Ok(Value::bytes(if is_little {
        int.to_le_bytes()[..size].to_vec()
    } else {
        int.to_be_bytes()[8 - size..].to_vec()
    }))
}

/// The bytes from one place up to another. A long part shares what it is taken from, and the
/// run says so: where it leaves the run it is copied.
fn part(bytes: &Bytes, from: usize, to: usize, work: &mut Work) -> Bytes {
    let part = bytes.part(from, to);
    if part.is_part() {
        work.made_a_part();
    }
    part
}

/// `slice` of bytes: one unit, however long the part is, since no more than [`SHORT`] bytes
/// are copied.
pub(super) fn slice(bytes: &Bytes, from: usize, to: usize, work: &mut Work) -> Fallible<Value> {
    work.count(1)?;
    Ok(Value::Bytes(part(bytes, from, to, work)))
}

/// `bytes.part`: so many bytes, or a failure. It counts as `slice` does.
pub(super) fn whole_part(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let (bytes, from, count) = (given.bytes(0)?, given.int(1)?, given.int(2)?);
    work.count(1)?;
    for (given_as, least) in [(from, PART_FROM), (count, PART_COUNT)] {
        if given_as < least.number {
            let message = format!("{}, and this is {given_as}", least.why);
            return Err(given.fail(FailureCode::BadInput, &message));
        }
    }
    // Two numbers from 0 on: their sum is no number below 0.
    let end = from as u64 + count as u64;
    let there = bytes.len();
    if end > there as u64 {
        let s = if count == 1 { "" } else { "s" };
        let message = format!(
            "to take {count} byte{s} from place {from} there have to be {end}, and there are {there}"
        );
        return Err(given.fail(FailureCode::BadInput, &message));
    }
    Ok(Value::Bytes(part(bytes, from as usize, end as usize, work)))
}

/// `split` of bytes, which counts the bytes that it goes through: up to its last cut, or all
/// of them where it cannot cut so often.
pub(super) fn split(given: &Given<'_>, bytes: &Bytes, work: &mut Work) -> Fallible<Value> {
    let sep = match given.value(1) {
        Value::Bytes(sep) => sep,
        Value::None => {
            let message = "bytes have no white space, so `sep` says between which bytes to split";
            return Err(given.fail(FailureCode::WrongKind, message));
        }
        _ => return Err(given.wrong(1, "bytes")),
    };
    let most = given.may_int(2)?;
    if most.is_some_and(|most| most < PARTS.number) {
        return Err(given.fail(FailureCode::OutOfRange, PARTS.why));
    }
    let most = most.map_or(usize::MAX, |most| {
        usize::try_from(most).unwrap_or(usize::MAX)
    });
    let read = bytes.reading();
    let mut parts = Vec::new();
    if sep.is_empty() {
        // Each byte is an element, which is what is counted.
        work.list_fits(read.len().min(most))?;
        let alone = if most > read.len() {
            read.len()
        } else {
            most - 1
        };
        for at in 0..alone {
            push(
                &mut parts,
                Value::Bytes(part(bytes, at, at + 1, work)),
                work,
            )?;
        }
        if alone < read.len() {
            push(
                &mut parts,
                Value::Bytes(part(bytes, alone, read.len(), work)),
                work,
            )?;
        }
        return Ok(Value::list(parts));
    }
    let sep = sep.reading();
    // What cannot stand in the bytes is not prepared for: that would take time for nothing.
    let sought = (sep.len() <= read.len()).then(|| Sought::new(&sep));
    let (mut from, mut counted) = (0, 0);
    loop {
        let cuts = parts.len() + 1 < most;
        let found = (sought.as_ref().filter(|_| cuts)).and_then(|of| of.first_in(&read, from));
        let through = match found {
            Some(at) => at + sep.len(),
            None if cuts => read.len(),
            None => from,
        };
        let blocks = through.div_ceil(SHORT);
        work.count((blocks - counted) as u64)?;
        counted = blocks;
        let Some(at) = found else {
            push(
                &mut parts,
                Value::Bytes(part(bytes, from, read.len(), work)),
                work,
            )?;
            return Ok(Value::list(parts));
        };
        push(&mut parts, Value::Bytes(part(bytes, from, at, work)), work)?;
        from = through;
    }
}

/// `join` with bytes between: the elements are bytes as well.
pub(super) fn join(
    given: &Given<'_>,
    list: &List,
    sep: &Bytes,
    work: &mut Work,
) -> Fallible<Value> {
    let sep = sep.reading();
    let mut joined = Vec::new();
    for (at, element) in list.iter().enumerate() {
        work.count(1)?;
        let Value::Bytes(element) = element else {
            let kind = element.kind().with_article();
            let message = format!(
                "with bytes as `sep` the elements are bytes, and the one at {at} is {kind}"
            );
            return Err(given.fail(FailureCode::WrongKind, &message));
        };
        if at > 0 {
            joined.extend_from_slice(&sep);
        }
        work.text_fits(joined.len() + element.len())?;
        joined.extend_from_slice(&element.reading());
    }
    work.through_text(joined.len())?;
    Ok(Value::bytes(joined))
}

#[cfg(test)]
mod base64 {
    use super::{NoBase64, read_base64, write_base64};

    /// Bytes as their bits, six at a time.
    fn written(bytes: &[u8], for_url: bool) -> String {
        let bits: Vec<u8> = (bytes.iter())
            .flat_map(|byte| (0..8).rev().map(move |at| byte >> at & 1))
            .collect();
        let last: &[u8] = if for_url { b"-_" } else { b"+/" };
        let digits: Vec<u8> = [b'A'..=b'Z', b'a'..=b'z', b'0'..=b'9']
            .into_iter()
            .flatten()
            .chain(last.iter().copied())
            .collect();
        let value = |six: &[u8]| (0..6).fold(0, |all, at| all * 2 + six.get(at).unwrap_or(&0));
        let digit = |six: &[u8]| char::from(digits[usize::from(value(six))]);
        let mut text: String = bits.chunks(6).map(digit).collect();
        while !for_url && !text.len().is_multiple_of(4) {
            text.push('=');
        }
        text
    }

    /// Of every length up to some pieces, and back; and with any one character another one, a
    /// text is that of the bytes that it gives, or none.
    #[test]
    fn bytes_and_their_text_are_those_of_their_bits() {
        let mut state = 7_u32;
        let mut next = || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        };
        for length in 0..200 {
            let bytes: Vec<u8> = (0..length).map(|_| next()).collect();
            for for_url in [false, true] {
                let mut text = String::from("before ");
                write_base64(&bytes, for_url, &mut text);
                let text = text.strip_prefix("before ").expect("what stood there");
                assert_eq!(text, written(&bytes, for_url));
                assert!(read_base64(text, for_url).is_ok_and(|read| read == bytes));
                for at in (0..text.len()).step_by(1 + text.len() / 16) {
                    let other = char::from(next() & 0x7F);
                    let changed = format!("{}{other}{}", &text[..at], &text[at + 1..]);
                    match read_base64(&changed, for_url) {
                        Ok(read) => {
                            let again = written(&read, for_url);
                            assert_eq!(again.trim_end_matches('='), changed.trim_end_matches('='));
                        }
                        // A `=` with another character behind it is none.
                        Err(NoBase64::Character(found)) => {
                            assert!(found == at || text[found..at].starts_with('='), "{changed}");
                        }
                        Err(_) => assert!(at + 3 >= text.len() || other == '=', "{changed}"),
                    }
                }
            }
        }
    }
}

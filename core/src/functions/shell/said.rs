//! What `echo` and `printf` write, since a shell may get it as its input:
//! `echo 'git push -f' | sh`. The words that the shell computes stand in it as they are
//! written.

use super::Word;
use crate::failure::{Fallible, Work};
use std::iter;

/// Which backslashes a text has read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reader {
    /// `echo -e`: a number has a `0` before its three digits.
    Echo,
    /// A word for `%b` of `printf`: the `0` may be left out.
    Word,
    /// The format of `printf`: a number has three digits, and quotes are read as well.
    Format,
}

/// Reads the backslash that stands at `at`, adds the character that it says, and gives
/// where the text goes on: nothing where the backslash says none that `$'…'`, `echo` and
/// `printf` all know. `octal` is where the digits of a number of base 8 may begin.
pub(super) fn escaped(
    bytes: &[u8],
    at: usize,
    octal: Option<usize>,
    said: &mut Vec<u8>,
) -> Option<usize> {
    let letter = *bytes.get(at + 1)?;
    let one = match letter {
        b'\\' => b'\\',
        b'a' => 0x07,
        b'b' => 0x08,
        b'e' | b'E' => 0x1b,
        b'f' => 0x0c,
        b'n' => b'\n',
        b'r' => b'\r',
        b't' => b'\t',
        b'v' => 0x0b,
        _ => {
            let (from, base, most) = match (letter, octal) {
                (b'x', _) => (at + 2, 16, 2),
                (b'u', _) => (at + 2, 16, 4),
                (b'U', _) => (at + 2, 16, 8),
                (b'0'..=b'7', Some(from)) => (from, 8, 3),
                _ => return None,
            };
            let digits = || {
                let digits = bytes.iter().skip(from).take(most);
                digits.map_while(|byte| char::from(*byte).to_digit(base))
            };
            let number = digits().fold(0_u32, |number, digit| {
                number.wrapping_mul(base).wrapping_add(digit)
            });
            let count = digits().count();
            if count == 0 && base == 16 {
                // Without a digit it is no number.
                said.extend_from_slice(&bytes[at..at + 2]);
            } else if most < 4 {
                said.push(number.to_le_bytes()[0]);
            } else {
                let character = char::from_u32(number).unwrap_or('\u{fffd}');
                said.extend_from_slice(character.encode_utf8(&mut [0; 4]).as_bytes());
            }
            return Some(from + count);
        }
    };
    said.push(one);
    Some(at + 2)
}

/// Adds a text with its backslashes read, and says whether it goes on behind it: `\c`
/// ends all that is written.
fn read(text: &str, reader: Reader, said: &mut Vec<u8>) -> bool {
    let bytes = text.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] != b'\\' {
            said.push(bytes[at]);
            at += 1;
            continue;
        }
        let next = bytes.get(at + 1).copied();
        let octal = match (reader, next) {
            (Reader::Echo | Reader::Word, Some(b'0')) => Some(at + 2),
            (Reader::Echo, _) => None,
            _ => Some(at + 1),
        };
        match next {
            Some(b'c') if reader != Reader::Format => return false,
            Some(quote @ (b'"' | b'\'' | b'?')) if reader == Reader::Format => {
                said.push(quote);
                at += 2;
            }
            _ => match escaped(bytes, at, octal, said) {
                Some(after) => at = after,
                None => {
                    said.push(b'\\');
                    at += 1;
                }
            },
        }
    }
    true
}

/// What was written as the text that a shell reads, which passes over a character 0.
fn text(mut said: Vec<u8>) -> String {
    said.retain(|byte| *byte != 0);
    String::from_utf8_lossy(&said).into_owned()
}

/// What `echo` writes with these words. Of a backslash the text does not say whether it
/// is read, since the shells differ and `-e` may come from a variable: there it is the
/// text with each backslash kept, and the one with all of them read.
pub(super) fn echo(words: &[Word]) -> Vec<String> {
    let is_option = |word: &&Word| {
        let letters = word.text.strip_prefix('-').unwrap_or("");
        !letters.is_empty()
            && letters
                .bytes()
                .all(|byte| matches!(byte, b'n' | b'e' | b'E'))
    };
    let options = words.iter().take_while(is_option).count();
    let kept = joined(&words[options..]);
    let mut said = Vec::new();
    if kept.contains('\\') {
        read(&kept, Reader::Echo, &mut said);
    }
    let read = (!said.is_empty()).then(|| text(said));
    iter::once(kept).chain(read).collect()
}

/// What `printf` writes with these words. Where the shell computes the format, each word
/// behind it may be written alone or beside the others.
pub(super) fn printf(words: &[Word], work: &mut Work) -> Fallible<Vec<String>> {
    let mut words = words;
    // Behind `-v` stands the variable that gets the text, which may be run from there.
    while let Some(first) = words.first() {
        let skipped = match first.text.as_str() {
            "-v" => 2,
            "--" => 1,
            text if text.starts_with("-v") => 1,
            _ => break,
        };
        words = words.get(skipped..).unwrap_or(&[]);
        if first.text == "--" {
            break;
        }
    }
    let Some((format, words)) = words.split_first() else {
        return Ok(Vec::new());
    };
    let mut texts = vec![filled(&format.text, words, work)?];
    if format.computed {
        texts.extend(words.iter().map(|word| word.text.clone()));
        texts.push(joined(words));
    }
    Ok(texts)
}

/// Words with a blank between two of them.
pub(super) fn joined(words: &[Word]) -> String {
    let words: Vec<&str> = words.iter().map(|word| word.text.as_str()).collect();
    words.join(" ")
}

/// What a width and a precision count to: more than a text may have, and no more than a
/// machine of 32 bits can add to one.
const MOST: u64 = 1 << 30;

/// A place in a format, `%-5.3s`, without what it says of the size of a number.
struct Slot {
    /// `-`: the blanks stand behind.
    left: bool,
    /// `#`: a number says its base.
    base: bool,
    /// The mark before a number that is not below 0.
    sign: &'static str,
    width: usize,
    /// The most characters of a text, and the fewest digits of a number.
    precision: Option<usize>,
    kind: u8,
}

/// The format with the words in its places, again and again while there are more words.
fn filled(format: &str, words: &[Word], work: &mut Work) -> Fallible<String> {
    let bytes = format.as_bytes();
    let mut words = words.iter().map(|word| word.text.as_str());
    let mut said = Vec::new();
    // What was gone through counts as what was written does: a format may be long and
    // write nothing.
    let mut gone = 0;
    loop {
        let before = words.len();
        gone += bytes.len();
        work.text_fits(gone.saturating_add(said.len()))?;
        work.through_text(bytes.len())?;
        let mut at = 0;
        while at < bytes.len() {
            // Up to the next place the format is a text with its backslashes read.
            let to = bytes[at..].iter().position(|byte| *byte == b'%');
            let to = to.map_or(bytes.len(), |to| at + to);
            read(&format[at..to], Reader::Format, &mut said);
            if to == bytes.len() {
                break;
            }
            if bytes.get(to + 1) == Some(&b'%') {
                said.push(b'%');
                at = to + 2;
                continue;
            }
            // Where a place is none, `printf` stops.
            let Some((place, after)) = Slot::read(format, to + 1, &mut words) else {
                return Ok(text(said));
            };
            let with = gone.saturating_add(said.len());
            work.text_fits(with.saturating_add(place.fewest()))?;
            if !place.fill(&format[to + 1..after], &mut words, &mut said) {
                return Ok(text(said));
            }
            at = after;
        }
        if words.len() == 0 || words.len() == before {
            work.text_fits(gone.saturating_add(said.len()))?;
            return Ok(text(said));
        }
    }
}

impl Slot {
    /// Reads the place behind the `%` before `at`, and gives where it is over. A `*` in
    /// it is the next word.
    fn read<'a>(
        format: &str,
        mut at: usize,
        words: &mut impl Iterator<Item = &'a str>,
    ) -> Option<(Self, usize)> {
        let bytes = format.as_bytes();
        let mut place = Self {
            left: false,
            base: false,
            sign: "",
            width: 0,
            precision: None,
            kind: 0,
        };
        while let Some(flag) = bytes.get(at) {
            match flag {
                b'-' => place.left = true,
                b'#' => place.base = true,
                b'+' => place.sign = "+",
                b' ' if place.sign.is_empty() => place.sign = " ",
                // A number may have zeros before it where another has blanks.
                b' ' | b'0' | b'\'' => {}
                _ => break,
            }
            at += 1;
        }
        let mut number = |at: &mut usize| {
            if bytes.get(*at) == Some(&b'*') {
                *at += 1;
                return words.next().map_or(0, whole);
            }
            let digits = bytes[*at..].iter().take_while(|byte| byte.is_ascii_digit());
            let digits = &format[*at..*at + digits.count()];
            *at += digits.len();
            digits
                .parse()
                .unwrap_or(if digits.is_empty() { 0 } else { i64::MAX })
        };
        // The same bound on every machine, so that one of 32 bits fails with the same.
        let count = |number: i64| number.unsigned_abs().min(MOST) as usize;
        let width = number(&mut at);
        place.left |= width < 0;
        place.width = count(width);
        if bytes.get(at) == Some(&b'.') {
            at += 1;
            // One below 0 is none.
            let precision = number(&mut at);
            place.precision = (precision >= 0).then(|| count(precision));
        }
        while matches!(bytes.get(at), Some(b'h' | b'j' | b'l' | b'L' | b't' | b'z')) {
            at += 1;
        }
        place.kind = *bytes.get(at).filter(|kind| kind.is_ascii())?;
        if place.kind == b'(' {
            // `%(…)T`, a time.
            at += format[at..].find(")T")? + 1;
        }
        Some((place, at + 1))
    }

    /// The fewest characters that it writes, whatever stands in it.
    fn fewest(&self) -> usize {
        let digits = match self.kind {
            b'd' | b'i' | b'u' | b'o' | b'x' | b'X' => self.precision.unwrap_or(0),
            _ => 0,
        };
        self.width.max(digits)
    }

    /// Adds what `printf` writes in the place, and says whether it goes on behind it.
    /// `written` is the place as it is written.
    fn fill<'a>(
        &self,
        written: &str,
        words: &mut impl Iterator<Item = &'a str>,
        said: &mut Vec<u8>,
    ) -> bool {
        let mut goes_on = true;
        let filled = match self.kind {
            b's' | b'b' | b'q' | b'Q' | b'c' => {
                let word = words.next().unwrap_or("");
                let mut bytes = Vec::new();
                if self.kind == b'b' {
                    goes_on = read(word, Reader::Word, &mut bytes);
                } else {
                    bytes.extend_from_slice(word.as_bytes());
                }
                let word = String::from_utf8_lossy(&bytes);
                let most = match self.kind {
                    b'c' => 1,
                    b'q' => usize::MAX,
                    _ => self.precision.unwrap_or(usize::MAX),
                };
                let word: String = word.chars().take(most).collect();
                if matches!(self.kind, b'q' | b'Q') {
                    super::quoted(&word)
                } else {
                    word
                }
            }
            b'd' | b'i' | b'u' | b'o' | b'x' | b'X' => self.number(words.next().map_or(0, whole)),
            // A number with a point stands as its word is written.
            b'a' | b'A' | b'e' | b'E' | b'f' | b'F' | b'g' | b'G' => {
                words.next().unwrap_or("0").to_owned()
            }
            // The number of what was written goes to a variable.
            b'n' => {
                words.next();
                return true;
            }
            // The time as its format is written, which may hold any text.
            b'(' => {
                words.next();
                let from = written.find('(').map_or(0, |at| at + 1);
                written[from..written.len() - 2].to_owned()
            }
            _ => return false,
        };
        let blanks = self.width.saturating_sub(filled.chars().count());
        let blanks = iter::repeat_n(b' ', blanks);
        if self.left {
            said.extend_from_slice(filled.as_bytes());
            said.extend(blanks);
        } else {
            said.extend(blanks);
            said.extend_from_slice(filled.as_bytes());
        }
        goes_on
    }

    /// A number as its place says it.
    fn number(&self, number: i64) -> String {
        let (sign, digits) = match self.kind {
            b'd' | b'i' if number < 0 => ("-", number.unsigned_abs().to_string()),
            b'd' | b'i' => (self.sign, number.to_string()),
            b'u' => ("", number.cast_unsigned().to_string()),
            b'o' => (if self.base { "0" } else { "" }, format!("{number:o}")),
            b'x' => (if self.base { "0x" } else { "" }, format!("{number:x}")),
            _ => (if self.base { "0X" } else { "" }, format!("{number:X}")),
        };
        let zeros = self.precision.unwrap_or(0).saturating_sub(digits.len());
        format!("{sign}{}{digits}", "0".repeat(zeros))
    }
}

/// A word as the whole number that `printf` takes it for, up to where it is none:
/// `0x1f`, `017`, `-3`, and `'a` for the number of a character.
fn whole(word: &str) -> i64 {
    let word = word.trim_start();
    if let Some(character) = word.strip_prefix(['\'', '"']) {
        return character
            .chars()
            .next()
            .map_or(0, |one| i64::from(u32::from(one)));
    }
    let (below, digits) = match word.strip_prefix('-') {
        Some(digits) => (true, digits),
        None => (false, word.strip_prefix('+').unwrap_or(word)),
    };
    let (base, digits) = if let Some(digits) = digits.strip_prefix(['0']) {
        match digits.strip_prefix(['x', 'X']) {
            Some(digits) => (16, digits),
            None => (8, digits),
        }
    } else {
        (10, digits)
    };
    let digits = digits.chars().map_while(|digit| digit.to_digit(base));
    let number = digits.fold(0_i64, |number, digit| {
        number
            .saturating_mul(i64::from(base))
            .saturating_add(i64::from(digit))
    });
    if below { -number } else { number }
}

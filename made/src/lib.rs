//! Files of cotl that are made from the grammar by choices.
//!
//! A maker writes the text of a file and chooses at each turn what stands next. The
//! tests of the language choose by a number, so that a number names a file, and the
//! fuzzer chooses by the bytes of an input, so that an input that it changes a little
//! is a file that differs a little. Every file that is made is of the grammar: what
//! reads it finds no error in it.
//!
//! This crate writes texts and knows nothing of what reads them.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod flows;
pub mod steps;
pub mod uses;
pub mod values;

/// What a maker chooses with.
pub trait Choices {
    /// A number below `most`, and 0 where `most` is 0.
    fn below(&mut self, most: usize) -> usize;

    /// Whether a thing is done, so many times in a hundred.
    fn chance(&mut self, of_a_hundred: usize) -> bool {
        self.below(100) < of_a_hundred
    }
}

/// Choices that follow from one number.
#[derive(Clone, Copy, Debug)]
pub struct Numbers(pub u64);

impl Choices for Numbers {
    fn below(&mut self, most: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % most.max(1)
    }
}

/// Choices that are read from bytes, one byte for each. Past the last byte every
/// choice is the first, with which a maker comes to its end.
#[derive(Clone, Copy, Debug)]
pub struct Bytes<'a>(pub &'a [u8]);

impl Bytes<'_> {
    /// How many bytes are not yet read.
    pub fn left(&self) -> usize {
        self.0.len()
    }
}

impl Choices for Bytes<'_> {
    fn below(&mut self, most: usize) -> usize {
        let Some((&byte, rest)) = self.0.split_first() else {
            return 0;
        };
        self.0 = rest;
        usize::from(byte) % most.max(1)
    }
}

/// The pack that the files of [`steps`] are written against, as a host with a desk
/// would have it: facts, of which three are streams and one is a family, and five
/// actions.
///
/// - `say` gives nothing, and `echo` gives its value back.
/// - `flaky` fails as often as `times` says for a key, and then gives a text.
/// - `boom` fails with the code that it is given.
/// - `big` gives a text of so many bytes or so many lists, or fails with it.
/// - `lines` is a stream of three texts, `numbers(n)` of the whole numbers up to `n`,
///   and `broken` of one number and then a failure.
/// - `mark.*` is a family of texts, of which a desk gives none: with it, a name with
///   dots is looked for among the names of a family as well.
pub const DESK: &str = r#"{
  "pack": "desk",
  "facts": [
    {"name": "ticks", "type": {"type": "integer"}},
    {"name": "folder", "type": {"type": "string"}},
    {"name": "lines", "stream": true},
    {"name": "numbers", "stream": true,
     "params": {"type": "object", "properties": {"n": {"type": "integer"}}, "required": ["n"]}},
    {"name": "broken", "stream": true},
    {"name": "mark.*", "type": {"type": "string"}}
  ],
  "actions": [
    {"name": "say", "main": "text",
     "params": {"type": "object", "properties": {
       "text": {"type": "string"}, "level": {"enum": ["info", "warn"]}},
       "required": ["text"]}},
    {"name": "echo", "main": "value",
     "params": {"type": "object", "properties": {"value": {}}, "required": ["value"]}},
    {"name": "flaky", "main": "key",
     "params": {"type": "object", "properties": {
       "key": {"type": "string"}, "times": {"type": "integer"}},
       "required": ["key"]}},
    {"name": "boom", "main": "code",
     "params": {"type": "object", "properties": {"code": {"type": "string"}}, "required": ["code"]}},
    {"name": "big", "main": "bytes",
     "params": {"type": "object", "properties": {
       "bytes": {"type": "integer"}, "fails": {"type": "boolean"}, "lists": {"type": "integer"}},
       "required": ["bytes"]}}
  ]
}"#;

/// A list that is written for a parameter of type `words`, of no element to three. Where
/// it may fail, one of eight elements is no text, and in a way that no reader of the file
/// sees: the list is refused where it is used, and is counted as any other.
fn texts(choices: &mut dyn Choices, may_fail: bool) -> String {
    let count = choices.below(4);
    let elements = (0..count).map(|_| match choices.below(8) {
        0 if may_fail => "[1, \"a\"][0]",
        1 => "[1, \"a\"][1]",
        2..=4 => "\"b c\"",
        _ => "\"a\"",
    });
    format!("[{}]", elements.collect::<Vec<_>>().join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_that_end_give_the_first_choice() {
        let mut bytes = Bytes(&[7, 250]);
        assert_eq!(bytes.below(5), 2);
        assert_eq!(bytes.below(100), 50);
        assert_eq!(bytes.left(), 0);
        assert_eq!(bytes.below(9), 0);
        assert!(bytes.chance(1));
    }

    #[test]
    fn a_file_is_made_from_no_bytes_and_from_any() {
        // Each maker ends, whatever it is given to choose with.
        for bytes in [&[][..], &[255; 4096][..], &[13; 4096][..]] {
            for holds in [steps::Holds::Sure, steps::Holds::Failing, steps::Holds::Any] {
                let file = steps::file(&mut Bytes(bytes), holds);
                assert!(file.contains("action main() {"), "{file}");
            }
            assert!(values::file(&mut Bytes(bytes)).contains("let r0 = "));
        }
    }

    #[test]
    fn a_number_names_a_file() {
        assert_eq!(
            steps::file_of(7, steps::Holds::Any),
            steps::file_of(7, steps::Holds::Any)
        );
        assert_ne!(
            steps::file_of(7, steps::Holds::Any),
            steps::file_of(8, steps::Holds::Any)
        );
        assert_eq!(values::file_of(7), values::file_of(7));
        assert_ne!(values::file_of(7), values::file_of(8));
    }
}

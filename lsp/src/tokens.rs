//! Semantic tokens: the marks of a document as the numbers of the protocol.

use cotl_core::tools::{Mark, What};

use crate::lines::Walk;

/// The types of tokens that the server names, in the order of their numbers.
pub const TYPES: [&str; 14] = [
    "comment",
    "string",
    "regexp",
    "number",
    "operator",
    "keyword",
    "function",
    "method",
    "variable",
    "parameter",
    "property",
    "event",
    "namespace",
    "type",
];

/// The modifiers of tokens that the server names, in the order of their bits.
pub const MODIFIERS: [&str; 3] = ["declaration", "readonly", "defaultLibrary"];

const DECLARATION: u32 = 1;
const READONLY: u32 = 1 << 1;
const LIBRARY: u32 = 1 << 2;

/// The type of a mark, as its number in [`TYPES`], and its modifiers, as bits in the
/// order of [`MODIFIERS`].
pub(crate) const fn shown(mark: &Mark) -> (u32, u32) {
    let given = if mark.given { DECLARATION } else { 0 };
    match mark.what {
        What::Comment => (0, 0),
        What::Text => (1, 0),
        What::Pattern => (2, 0),
        What::Number => (3, 0),
        What::Operator => (4, 0),
        What::Word => (5, 0),
        What::FunctionOfLanguage => (6, LIBRARY),
        What::Function => (6, given),
        What::ActionOfHost => (7, LIBRARY),
        What::Action => (7, given),
        What::Fact => (8, READONLY | LIBRARY),
        What::Let => (8, READONLY | given),
        What::Kept | What::Name => (8, given),
        What::Parameter => (9, given),
        What::Argument => (9, 0),
        What::Field => (10, 0),
        What::Event => (11, 0),
        What::File | What::Place => (12, given),
        What::Type => (13, given),
    }
}

/// The five numbers of each token: how many lines it stands after the token before
/// it, how many code units after the start of that token or of its line, its length
/// in code units, its type and its modifiers. A mark that goes over several lines is a
/// token for each of its lines.
pub(crate) fn data(text: &str, marks: &[Mark]) -> Vec<u32> {
    let mut data = Vec::with_capacity(marks.len() * 5);
    let mut walk = Walk::new(text);
    let mut before = (0u32, 0u32);
    for mark in marks {
        let (kind, modifiers) = shown(mark);
        let end = (mark.bytes.1 as usize).min(text.len());
        walk.to(mark.bytes.0 as usize);
        while walk.at() < end {
            // The part of the mark on this line.
            let (line, start) = walk.position();
            while walk.at() < end && !walk.at_line_end() {
                walk.step();
            }
            let length = walk.position().1 - start;
            if length > 0 {
                let from = if line == before.0 {
                    start - before.1
                } else {
                    start
                };
                data.extend([line - before.0, from, length, kind, modifiers]);
                before = (line, start);
            }
            // The end of the line is passed, with the two characters that it may be.
            while walk.at() < end && walk.at_line_end() {
                walk.step();
            }
        }
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(what: What, given: bool, start: u32, end: u32) -> Mark {
        Mark {
            what,
            given,
            bytes: (start, end),
            given_at: None,
        }
    }

    #[test]
    fn a_token_is_five_numbers_from_the_token_before() {
        let text = "let é = 'a\r\n😀b' # x\nf()";
        let marks = [
            mark(What::Word, false, 0, 3),
            mark(What::Let, true, 4, 6),
            // A text over two lines: a token on each, without the end of the line.
            mark(What::Text, false, 9, 19),
            mark(What::Comment, false, 20, 23),
            mark(What::FunctionOfLanguage, false, 24, 25),
        ];
        assert_eq!(
            data(text, &marks),
            [
                [0, 0, 3, 5, 0],
                [0, 4, 1, 8, READONLY | DECLARATION],
                [0, 4, 2, 1, 0],
                [1, 0, 4, 1, 0],
                [0, 5, 3, 0, 0],
                [1, 0, 1, 6, LIBRARY],
            ]
            .concat()
        );
        assert_eq!(data("", &[]), []);
        // A mark that ends past the text ends with the text.
        assert_eq!(
            data("ab", &[mark(What::Word, false, 1, 9)]),
            [0, 1, 1, 5, 0]
        );
    }
}

//! Where something stands in a text.
//!
//! The reader works with offsets in bytes, which are small and cheap to compare. A person
//! and an editor work with lines and columns, so a finding is given in those: [`Lines`]
//! turns the one into the other.

use std::cell::OnceCell;

/// Where a step stands: its file, by the name under which the file was loaded, and its
/// line, from 1.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Origin {
    /// The name under which the file was loaded.
    pub file: std::sync::Arc<str>,
    /// The line on which the step begins.
    pub line: u32,
}

/// A part of a text: from the byte where it begins up to the byte past its end.
///
/// 32 bits hold every offset: of a text that has more bytes than [`Span::MOST`]
/// nothing is read, whatever limit a place sets for a file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Span {
    pub(crate) start: u32,
    pub(crate) end: u32,
}

impl Span {
    /// The most bytes of a text of which a span tells a part.
    pub(crate) const MOST: usize = u32::MAX as usize;

    pub(crate) const fn new(start: usize, end: usize) -> Self {
        Self {
            start: start as u32,
            end: end as u32,
        }
    }

    /// The part from the start of this one to the end of another.
    pub(crate) const fn to(self, other: Self) -> Self {
        Self {
            start: self.start,
            end: if other.end > self.start {
                other.end
            } else {
                self.end
            },
        }
    }

    pub(crate) fn of(self, source: &str) -> &str {
        source
            .get(self.start as usize..self.end as usize)
            .unwrap_or("")
    }
}

/// A place in a text as a person counts it: the line and the column, each from 1.
///
/// A column counts characters, so a letter with an accent, a Chinese character and a tab
/// are one column each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Position {
    /// The line, from 1.
    pub line: u32,
    /// The column in characters, from 1.
    pub column: u32,
}

/// The line and the column with a colon between them, as `3:7`.
impl std::fmt::Display for Position {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.line, self.column)
    }
}

/// The starts of the lines of a text, to turn an offset into a line and a column. They are
/// looked for when the first offset is asked for: most texts have nothing to be told of.
#[derive(Debug)]
pub(crate) struct Lines<'a> {
    source: &'a str,
    starts: OnceCell<Vec<u32>>,
}

impl<'a> Lines<'a> {
    pub(crate) fn new(source: &'a str) -> Self {
        let starts = OnceCell::new();
        Self { source, starts }
    }

    /// The text whose lines they are.
    pub(crate) fn source(&self) -> &'a str {
        self.source
    }

    /// The offset at which each line begins.
    pub(crate) fn starts(&self) -> &[u32] {
        self.starts.get_or_init(|| Self::looked_for(self.source))
    }

    fn looked_for(source: &str) -> Vec<u32> {
        const ONES: u64 = u64::MAX / 0xff;
        const LOW: u64 = 0x7f * ONES;
        let mut starts = vec![0];
        let (eights, rest) = source.as_bytes().as_chunks::<8>();
        for (eight, bytes) in eights.iter().enumerate() {
            // The high bit of each byte that is a line feed, and of no other.
            let others = u64::from_le_bytes(*bytes) ^ (u64::from(b'\n') * ONES);
            let mut feeds = !(((others & LOW) + LOW) | others | LOW);
            while feeds != 0 {
                starts.push((eight * 8) as u32 + feeds.trailing_zeros() / 8 + 1);
                feeds &= feeds - 1;
            }
        }
        let before = source.len() - rest.len();
        for (at, byte) in rest.iter().enumerate() {
            if *byte == b'\n' {
                starts.push((before + at) as u32 + 1);
            }
        }
        starts
    }

    /// The line and the column of an offset. An offset past the end is the end.
    pub(crate) fn position(&self, offset: u32) -> Position {
        let offset = (offset as usize).min(self.source.len());
        let starts = self.starts();
        let line = starts.partition_point(|&start| start as usize <= offset) - 1;
        let start = starts[line] as usize;
        // An offset inside a character counts as the character it is in.
        let column = self.source.as_bytes()[start..offset]
            .iter()
            .filter(|&&b| !is_continuation(b));
        Position {
            line: line as u32 + 1,
            column: column.count() as u32 + 1,
        }
    }

    /// The text of a line, from 1, without the mark of its end.
    #[cfg(test)]
    pub(crate) fn line(&self, line: u32) -> &'a str {
        let at = line as usize - 1;
        let start = self.starts()[at] as usize;
        let end = (self.starts())
            .get(at + 1)
            .map_or(self.source.len(), |&next| next as usize);
        self.source[start..end].trim_end_matches(['\n', '\r'])
    }
}

/// Whether a byte of UTF-8 goes on with a character that began before it.
const fn is_continuation(byte: u8) -> bool {
    byte & 0xC0 == 0x80
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_count_lines_and_characters() {
        let source = "ab\n名字 = 1\n\nz";
        let lines = Lines::new(source);
        assert_eq!(lines.position(0), Position { line: 1, column: 1 });
        assert_eq!(lines.position(2), Position { line: 1, column: 3 });
        assert_eq!(lines.position(3), Position { line: 2, column: 1 });
        // "名字" is six bytes and two columns.
        assert_eq!(lines.position(9), Position { line: 2, column: 3 });
        assert_eq!(lines.position(14), Position { line: 3, column: 1 });
        assert_eq!(lines.position(15), Position { line: 4, column: 1 });
        assert_eq!(lines.position(99), Position { line: 4, column: 2 });
        assert_eq!(lines.line(2), "名字 = 1");
        assert_eq!(lines.line(3), "");
    }

    /// A text of which nothing is told is not gone through for its lines.
    #[test]
    fn the_lines_are_looked_for_once_a_place_is_asked_for() {
        let lines = Lines::new("a\nb");
        assert!(lines.starts.get().is_none());
        assert_eq!(lines.position(2), Position { line: 2, column: 1 });
        assert_eq!(lines.starts.get().map(Vec::len), Some(2));
    }

    /// The lines begin behind the line feeds, wherever these stand among the eight bytes
    /// that are looked at together, and behind no byte that is like one.
    #[test]
    fn a_line_begins_behind_each_line_feed() {
        let near = [
            "\u{0b}",
            "\u{09}",
            "\u{00}",
            "\u{8a}",
            "\u{7f}",
            "x",
            "\u{10ffff}",
        ];
        for (at, other) in near.iter().cycle().take(200).enumerate() {
            let mut source = "\n".repeat(at % 3) + &other.repeat(at);
            source.push('\n');
            source.push_str(&"\n\u{0b}".repeat(at % 11));
            source.push_str(other);
            let feeds = source
                .bytes()
                .enumerate()
                .filter(|(_, byte)| *byte == b'\n');
            let mut wanted = vec![0];
            wanted.extend(feeds.map(|(at, _)| at as u32 + 1));
            assert_eq!(Lines::new(&source).starts(), wanted, "{source:?}");
        }
    }

    #[test]
    fn a_span_joins_and_cuts() {
        let source = "let a = 1";
        let a = Span::new(4, 5);
        let one = Span::new(8, 9);
        assert_eq!(a.to(one).of(source), "a = 1");
        assert_eq!(one.to(a), one);
    }
}

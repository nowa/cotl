//! Positions as the protocol counts them: a line from 0, and in it the UTF-16 code
//! units before a character. A line ends with a line feed, with a carriage return and
//! a line feed, or with a carriage return alone. No position is past the end of its
//! line: between a carriage return and its line feed is the end of the line.

/// A place in a text: its line, and the code units before it in the line.
pub(crate) type Position = (u32, u32);

/// Goes through a text from its start, and knows the position of where it stands.
pub(crate) struct Walk<'a> {
    text: &'a str,
    at: usize,
    line: u32,
    character: u32,
}

impl<'a> Walk<'a> {
    pub(crate) const fn new(text: &'a str) -> Self {
        Self {
            text,
            at: 0,
            line: 0,
            character: 0,
        }
    }

    pub(crate) const fn at(&self) -> usize {
        self.at
    }

    pub(crate) const fn position(&self) -> Position {
        (self.line, self.character)
    }

    /// The character that is next, where the text goes on.
    pub(crate) fn next(&self) -> Option<char> {
        self.text[self.at..].chars().next()
    }

    /// Whether a line ends where the walk stands.
    pub(crate) fn at_line_end(&self) -> bool {
        matches!(self.next(), Some('\n' | '\r'))
    }

    /// Passes the next character.
    pub(crate) fn step(&mut self) {
        let Some(c) = self.next() else {
            return;
        };
        self.at += c.len_utf8();
        match c {
            // With a line feed after it, the line ends at the line feed, and the
            // carriage return is no character of the line.
            '\r' if self.text.as_bytes().get(self.at) == Some(&b'\n') => {}
            '\n' | '\r' => {
                self.line += 1;
                self.character = 0;
            }
            _ => self.character += c.len_utf16() as u32,
        }
    }

    /// Goes on to a byte of the text: to the character that holds it, and no further
    /// than the end. A byte that was passed is where the walk stands.
    pub(crate) fn to(&mut self, offset: usize) -> Position {
        let offset = offset.min(self.text.len());
        while self.at < offset && self.at + self.next().map_or(1, char::len_utf8) <= offset {
            self.step();
        }
        self.position()
    }
}

/// The positions of bytes of a text, each asked for by its offset.
pub(crate) struct Positions(Vec<(usize, Position)>);

impl Positions {
    /// Finds the positions of these bytes in one pass over the text.
    pub(crate) fn of(text: &str, offsets: impl Iterator<Item = usize>) -> Self {
        let mut offsets: Vec<usize> = offsets.collect();
        cotl_core::order::all(&mut offsets);
        offsets.dedup();
        let mut walk = Walk::new(text);
        Self(
            offsets
                .into_iter()
                .map(|offset| (offset, walk.to(offset)))
                .collect(),
        )
    }

    /// The position of a byte that was asked for.
    pub(crate) fn at(&self, offset: usize) -> Position {
        match self.0.binary_search_by_key(&offset, |(offset, _)| *offset) {
            Ok(at) => self.0[at].1,
            Err(_) => (0, 0),
        }
    }
}

/// The byte of a position: the start of the character that the code unit is of. A
/// line past the last is the end of the text, and a character past the end of its
/// line is the end of the line.
pub(crate) fn offset(text: &str, (line, character): (u64, u64)) -> usize {
    let mut walk = Walk::new(text);
    while u64::from(walk.line) < line && walk.next().is_some() {
        walk.step();
    }
    if u64::from(walk.line) < line {
        return text.len();
    }
    while let Some(c) = walk.next() {
        let after = u64::from(walk.character) + c.len_utf16() as u64;
        if walk.at_line_end() || after > character {
            break;
        }
        walk.step();
    }
    walk.at()
}

/// The whole lines of a text that another text writes in another way: the bytes at
/// which they begin and end in the text, and what the other text has in their place.
/// Nothing where the two are the same.
///
/// Each end stands at the head of a line or at the end of the text, so neither
/// stands between a carriage return and its line feed, where the protocol has no
/// position.
pub(crate) fn apart<'a>(text: &str, anew: &'a str) -> Option<(usize, usize, &'a str)> {
    if text == anew {
        return None;
    }
    let (old, new) = (text.as_bytes(), anew.as_bytes());
    let same = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    // The head of the first line that differs.
    let head = old[..same].iter().rposition(|byte| *byte == b'\n');
    let from = head.map_or(0, |feed| feed + 1);
    let ends = old[from..].iter().rev().zip(new[from..].iter().rev());
    let same = ends.take_while(|(a, b)| a == b).count();
    // The head of the first line from which the two are the same to their ends: a
    // head in both, so that whole lines stand in the place of whole lines.
    let to = old.len() - same;
    let heads = |text: &[u8], at: usize| at == from || text[at - 1] == b'\n';
    let to = if heads(old, to) && heads(new, new.len() - same) {
        to
    } else {
        let feed = old[to..].iter().position(|byte| *byte == b'\n');
        feed.map_or(old.len(), |feed| to + feed + 1)
    };
    Some((from, to, &anew[from..new.len() - (old.len() - to)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lines_that_differ_are_whole_lines() {
        // The same text has no such lines.
        assert_eq!(apart("a\nb\n", "a\nb\n"), None);
        assert_eq!(apart("", ""), None);
        // One line in the middle: from its head to the head of the next.
        assert_eq!(apart("a\nb  c\nd\n", "a\nb c\nd\n"), Some((2, 7, "b c\n")));
        // The first line and the last, and a text that ends without a line end.
        assert_eq!(apart("a  b\nc\n", "a b\nc\n"), Some((0, 5, "a b\n")));
        assert_eq!(apart("a\nb  c", "a\nb c\n"), Some((2, 6, "b c\n")));
        assert_eq!(apart("a\nb\n\n\n", "a\nb\n"), Some((4, 6, "")));
        assert_eq!(apart("", "a\n"), Some((0, 0, "a\n")));
        assert_eq!(apart("a\n", ""), Some((0, 2, "")));
        // Lines that are the same between two that differ are in the part.
        assert_eq!(
            apart("a  b\nc\nd  e\nf\n", "a b\nc\nd e\nf\n"),
            Some((0, 12, "a b\nc\nd e\n"))
        );
        // A line feed that was a carriage return and a line feed: the two texts are
        // the same up to the return and from the feed, and the part is the line.
        assert_eq!(apart("a\r\nb\n", "a\nb\n"), Some((0, 3, "a\n")));
        assert_eq!(apart("a\nb\r\nc\n", "a\nb\nc\n"), Some((2, 5, "b\n")));
        assert_eq!(apart("a\nb\n", "a\r\nb\r\n"), Some((0, 4, "a\r\nb\r\n")));
        // Where the same end begins at a head of the text and inside a line of the
        // other, the part goes on to the next head of both.
        assert_eq!(
            apart("a\r\n1,\n2]\r\n", "a\r\n  1,\r\n  2]\r\n"),
            Some((3, 10, "  1,\r\n  2]\r\n"))
        );
        // A character of several bytes whose first bytes are the same in both.
        assert_eq!(
            apart("x\n\u{e9}\n", "x\n\u{e8}\n"),
            Some((2, 5, "\u{e8}\n"))
        );
        // What is put in the place of the part makes the other text, whatever the two.
        let texts = [
            "", "a", "a\n", "a\r\n", "a\nb", "a\n\nb\n", "\n", "\r\n\r\n", "b\na\n",
        ];
        for text in texts {
            for anew in texts {
                let Some((from, to, with)) = apart(text, anew) else {
                    assert_eq!(text, anew);
                    continue;
                };
                assert_eq!(format!("{}{with}{}", &text[..from], &text[to..]), anew);
                for end in [from, to] {
                    let at_head = end == 0 || text.as_bytes()[end - 1] == b'\n';
                    assert!(at_head || end == text.len(), "{text:?} {anew:?} {end}");
                }
                let whole = with.is_empty() || with.ends_with('\n') || to == text.len();
                assert!(whole, "{text:?} {anew:?} {with:?}");
            }
        }
    }

    #[test]
    fn a_position_is_a_line_and_code_units() {
        // `é` is one unit and two bytes, `😀` two units and four bytes.
        let text = "aé😀b\r\nc\rd\n\ne";
        let positions = Positions::of(
            text,
            [14, 0, 1, 3, 7, 8, 9, 10, 11, 12, 13, 15, 99].into_iter(),
        );
        let expected = [
            (0, (0, 0)),
            (1, (0, 1)),
            (3, (0, 2)),
            (7, (0, 4)),
            (8, (0, 5)),
            // Between the carriage return and its line feed is the end of the line.
            (9, (0, 5)),
            (10, (1, 0)),
            (11, (1, 1)),
            // A carriage return alone ends a line.
            (12, (2, 0)),
            (13, (2, 1)),
            (14, (3, 0)),
            (15, (4, 0)),
            (99, (4, 1)),
        ];
        for (byte, position) in expected {
            assert_eq!(positions.at(byte), position, "byte {byte}");
        }
        // A byte inside a character is the character's.
        assert_eq!(Positions::of(text, [5].into_iter()).at(5), (0, 2));
        // And back: the byte of each position.
        for (byte, position) in expected {
            if byte == 9 || byte == 99 {
                continue;
            }
            let (line, character) = position;
            assert_eq!(
                offset(text, (u64::from(line), u64::from(character))),
                byte,
                "{position:?}"
            );
        }
        // Inside the two units of a character is its start; past the end of a line
        // is the end of the line; past the last line is the end of the text.
        assert_eq!(offset(text, (0, 3)), 3);
        assert_eq!(offset(text, (0, 99)), 8);
        assert_eq!(offset(text, (1, 99)), 11);
        assert_eq!(offset(text, (4, 99)), 16);
        assert_eq!(offset(text, (5, 0)), 16);
        assert_eq!(offset("", (0, 0)), 0);
    }
}

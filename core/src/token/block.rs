//! Text blocks: texts of several lines between three quotes, without the indentation of the
//! code around them.
//!
//! A block is read in one pass, as any other text. Its margin is what stands before its last
//! quotes, and is known only there. So the reader notes where each line of the block begins in
//! what it has read, and takes the margin away once it is at the end.

use super::{Kind, Lexer};
use crate::finding::{Found, Level};
use crate::span::Span;

/// A line of a block.
struct Line {
    /// Where it begins in the file.
    at: usize,
    /// How much white space it begins with.
    white: usize,
    /// Whether it holds nothing else: it is then an empty line of the value.
    blank: bool,
    /// Where that white space stands in what was read: the number of the text, and the
    /// place in it.
    text: usize,
    from: usize,
}

/// What is known of a block while it is read.
struct Block {
    /// Its first quote, or the `f` before it.
    start: usize,
    quote: u8,
    /// Whether it has values in braces.
    values: bool,
    lines: Vec<Line>,
    /// The plain text that was read since the last value, and where it begins.
    piece: String,
    from: usize,
    /// Whether nothing but white space stands so far on the line of the value.
    bare: bool,
    /// The backslash that ended the line before, where nothing was read since.
    folded: Option<usize>,
    /// Where the line ends that is being read, once that was asked.
    line_ends: usize,
    /// Whether a value was not closed on its line, so that a brace behind it may be its own.
    left_open: bool,
}

/// Whether the first three bytes are one: where the first is a quote, those of a text block.
#[inline]
pub(crate) const fn begins_with_three(bytes: &[u8]) -> bool {
    matches!(bytes, [one, two, three, ..] if *one == *two && *two == *three)
}

impl Lexer<'_> {
    /// Whether three quotes of one kind stand here.
    #[inline]
    pub(super) fn are_three(&self) -> bool {
        begins_with_three(&self.bytes[self.at..])
    }

    /// A text block whose first quotes stand here, behind the `f` of one with values.
    pub(super) fn block(&mut self, start: usize, values: bool) {
        let quote = self.peek(0);
        self.at += 3;
        let opened = self.at;
        self.at += white(&self.bytes[opened..]);
        if self.at < self.bytes.len()
            && !self.is_line_end()
            && self.begins_too_early(start, opened, values)
        {
            return;
        }
        let (tokens, texts) = (self.out.tokens.len(), self.out.texts.len());
        let slashes = self.slashes.len();
        let (line, begun) = (self.line, self.begun);
        if values {
            let at = std::mem::replace(&mut self.at, opened);
            self.push(Kind::TextOpen, start);
            self.at = at;
        }
        let mut block = Block {
            start,
            quote,
            values,
            lines: Vec::new(),
            piece: String::new(),
            from: self.at,
            bare: true,
            folded: None,
            line_ends: 0,
            left_open: false,
        };
        if self.at < self.bytes.len() {
            self.next_line(&mut block);
        }
        while self.at < self.bytes.len() {
            if self.ends_here(&mut block) {
                self.slashes_told();
                return;
            }
            self.goes_on(&mut block);
        }
        // It goes to the end of the file: what follows was most likely meant as its text, and
        // is not read as anything else.
        self.out.tokens.truncate(tokens);
        self.out.texts.truncate(texts);
        self.slashes.truncate(slashes);
        self.found(
            Found::syntax(Span::new(start, opened), "a text block is not closed")
                .hint("three quotes of the same kind end it, on a line of their own"),
        );
        (self.line, self.begun) = (line, begun);
        let text = self.text(String::new());
        self.push(Kind::Text(text), start);
    }

    /// Three quotes behind a word that stands before one pair of them, as `re` does. They are
    /// read as a block, so that what it holds is not read as anything else.
    pub(super) fn block_of_no_text(&mut self, start: usize) {
        let word = &self.source[start..self.at];
        let found = self.found.len();
        let (at, opened) = (self.at, self.at + 3);
        self.block(at, false);
        let inside = self.found.take_after(found);
        let message = format!("`{word}` does not stand before three quotes");
        // Of one line it is what it was meant as, between two quotes.
        let of_one_line = |found: &Found| found.span.start as usize == at && found.fix.is_some();
        let found = if let Some(inside) = inside.into_iter().find(of_one_line) {
            let fix = format!("{word}{}", inside.fix.unwrap_or_default());
            let span = Span::new(start, inside.span.end as usize);
            Found::syntax(span, message).fix(fix)
        } else {
            Found::syntax(Span::new(start, opened), message)
                .hint("three quotes begin a text of several lines")
        };
        self.found(found);
    }

    fn is_line_end(&self) -> bool {
        matches!((self.peek(0), self.peek(1)), (b'\n', _) | (b'\r', b'\n'))
    }

    /// Where the line ends on which the place `at` stands: at its line feed, or at the
    /// carriage return before that. The last line of a file may have none, and a carriage
    /// return at its end is a character of it.
    fn line_ends(&self, at: usize) -> usize {
        let left = &self.source[at..];
        let Some(end) = left.find('\n') else {
            return self.source.len();
        };
        let line = &left[..end];
        at + line.strip_suffix('\r').unwrap_or(line).len()
    }

    /// Something stands behind the first quotes. Whether the block ends on that line as well:
    /// it is then read as the text of one line that it is. What stands there is left out
    /// otherwise, and the block is read from the next line.
    fn begins_too_early(&mut self, start: usize, opened: usize, values: bool) -> bool {
        let message = "a text block begins on the line behind its first quotes";
        let quote = self.bytes[opened - 1];
        let mut at = opened;
        // No further than the last quotes, since a line may hold many of these.
        let close = loop {
            match &self.bytes[at..] {
                [] | [b'\n', ..] => break None,
                [a, b, c, ..] if [*a, *b, *c] == [quote; 3] => break Some(at),
                [b'\\', after, ..] if quote == b'"' && *after != b'\n' => at += 2,
                _ => at += 1,
            }
        };
        let Some(close) = close else {
            let found = Found::syntax(Span::new(start, opened), message);
            self.found(found.hint("what stands behind the quotes goes to the next line"));
            self.at = self.line_ends(opened);
            return false;
        };
        let text = &self.source[opened..close];
        let is_plain = !text.contains(['\\', char::from(quote)]);
        // Two quotes with nothing in them and a third behind them would begin a block again.
        let stays_open = text.is_empty() && self.bytes.get(close + 3) == Some(&quote);
        let found = Found::syntax(Span::new(start, close + 3), message)
            .hint("a text of one line stands between two quotes");
        if is_plain && !stays_open {
            let (word, quote) = (&self.source[start..opened - 3], char::from(quote));
            self.found(found.fix(format!("{word}{quote}{text}{quote}")));
        } else {
            self.found(found);
        }
        self.at = opened;
        if !(values && is_plain && self.pieces(start, quote)) {
            self.at = close + 3;
            let text = self.text(text.to_owned());
            self.push(Kind::Text(text), start);
        }
        self.at = close + 3;
        true
    }

    /// The line end that stands here, and the white space at the head of the next line.
    fn next_line(&mut self, block: &mut Block) {
        self.at += usize::from(self.peek(0) == b'\r') + 1;
        self.line += 1;
        let at = self.at;
        self.at += white(&self.bytes[at..]);
        block.lines.push(Line {
            at,
            white: self.at - at,
            blank: self.is_line_end(),
            text: self.out.texts.len(),
            from: block.piece.len(),
        });
        block.piece.push_str(&self.source[at..self.at]);
    }

    /// Whether the last quotes of the block stand here: the block is then read.
    fn ends_here(&mut self, block: &mut Block) -> bool {
        if self.peek(0) != block.quote || !self.are_three() {
            return false;
        }
        let quotes = self.at;
        let last = (block.lines).pop_if(|last| last.at + last.white == quotes);
        let margin = if let Some(last) = last {
            // This line, and the line end before it, are no part of the value.
            block.piece.truncate(last.from);
            if let Some(at) = block.folded {
                let message = "the last line of a text block ends with a backslash";
                self.found(Found::syntax(Span::new(at, at + 1), message).fix(""));
            } else if !block.lines.is_empty() {
                block.piece.pop();
            }
            self.margin_missed(&block.lines, Span::new(last.at, quotes));
            last.white
        } else {
            self.ends_too_early(block)
        };
        self.piece(&mut block.piece, block.from);
        self.at += 3;
        if block.values {
            self.push(Kind::TextClose, self.at - 3);
        } else {
            let of_piece = |kind| match kind {
                Kind::TextPiece(text) => Some(text),
                _ => None,
            };
            // Its one piece is the token.
            let text = self.out.tokens.last().and_then(|last| of_piece(last.kind));
            let text = if let Some(text) = text {
                self.out.tokens.pop();
                text
            } else {
                self.text(String::new())
            };
            self.push(Kind::Text(text), block.start);
        }
        self.without_margin(&block.lines, margin);
        true
    }

    /// The last quotes stand behind something on their line. The fix puts them on a line of
    /// their own, behind the white space that all lines begin with, which it gives.
    fn ends_too_early(&mut self, block: &mut Block) -> usize {
        // Of more quotes than three the last three are those of the block.
        let quotes = (self.bytes[self.at..].iter()).take_while(|byte| **byte == block.quote);
        self.at += quotes.count() - 3;
        let source = self.source;
        let of_line = |line: &Line| &source[line.at..line.at + line.white];
        let mut lines = block.lines.iter().filter(|line| !line.blank);
        let mut margin = lines.next().map_or("", of_line);
        for line in lines {
            let both = margin.bytes().zip(of_line(line).bytes());
            margin = &margin[..both.take_while(|(a, b)| a == b).count()];
        }
        let end = self.line_ends(block.start);
        let line_end = if self.bytes.get(end) == Some(&b'\r') {
            "\r\n"
        } else {
            "\n"
        };
        let span = Span::new(self.at, self.at + 3);
        let message = "the last quotes of a text block stand on a line of their own";
        let hint = if block.quote == b'"' {
            "three double quotes of the text itself are written `\\\"\"\"`"
        } else {
            "three single quotes of the text itself stand in a block between double quotes"
        };
        let fix = format!("{line_end}{margin}{}", span.of(source));
        self.found(Found::syntax(span, message).hint(hint).fix(fix));
        margin.len()
    }

    /// Tells of the first line that does not begin with the margin of its block.
    fn margin_missed(&mut self, lines: &[Line], margin: Span) {
        let margin = margin.of(self.source);
        let misses = |line: &&Line| !line.blank && !self.source[line.at..].starts_with(margin);
        let mut missing = lines.iter().filter(misses);
        let Some(first) = missing.next() else {
            return;
        };
        let more = missing.count();
        let white = &self.source[first.at..first.at + first.white];
        let mut hint = format!(
            "what stands before the last quotes is the margin of each line: {}",
            said(margin)
        );
        if white.contains('\t') != margin.contains('\t') {
            hint.push_str("; a tab is not counted as spaces");
        }
        if more > 0 {
            hint.push_str(&format!(
                "; {} without it",
                counted_of(more, "more line is", "more lines are")
            ));
        }
        let one = self.source[first.at..].chars().next();
        let end = first.at + first.white.max(one.map_or(1, char::len_utf8));
        let message = "this line of a text block does not begin with the margin of the block";
        self.found(Found::syntax(Span::new(first.at, end), message).hint(hint));
    }

    /// Takes the margin of a block out of what was read of its lines, and all of a line that
    /// holds nothing but white space.
    fn without_margin(&mut self, lines: &[Line], margin: usize) {
        let cut = |line: &Line| {
            if line.blank {
                line.white
            } else {
                line.white.min(margin)
            }
        };
        let mut lines = lines.iter().filter(|line| cut(line) > 0).peekable();
        while let Some(text) = lines.peek().map(|line| line.text) {
            let Some(read) = self.out.texts.get_mut(text) else {
                return;
            };
            let mut made = String::with_capacity(read.len());
            let mut at = 0;
            while let Some(line) = lines.next_if(|line| line.text == text) {
                made.push_str(&read[at..line.from]);
                at = line.from + cut(line);
            }
            made.push_str(&read[at..]);
            *read = made;
        }
    }

    /// Reads on in a block: a line end, an escape, a value or a row of plain characters.
    fn goes_on(&mut self, block: &mut Block) {
        let is_double = block.quote == b'"';
        match (self.peek(0), self.peek(1)) {
            (b'\n', _) | (b'\r', b'\n') => {
                block.piece.push('\n');
                self.next_line(block);
                (block.bare, block.folded) = (true, None);
                return;
            }
            (b'\\', _) if is_double => {
                let at = self.at;
                self.at += 1 + white(&self.bytes[at + 1..]);
                if self.is_line_end() {
                    if self.at > at + 1 {
                        let message = "white space stands behind the backslash that ends a line";
                        let span = Span::new(at + 1, self.at);
                        self.found(Found::syntax(span, message).fix(""));
                    }
                    self.next_line(block);
                    // The line of the value goes on, as bare as it was.
                    block.folded = Some(at);
                    return;
                }
                self.at = at;
                self.escape(&mut block.piece);
            }
            (b'{', b'{') if block.values => {
                block.piece.push('{');
                self.at += 2;
            }
            (b'}', b'}') if block.values => {
                block.piece.push('}');
                self.at += 2;
            }
            (b'}', _) if block.values && !block.left_open => self.lone_brace(&mut block.piece),
            (b'{', _) if block.values => self.value_on_its_line(block),
            _ => {
                let (quote, values) = (block.quote, block.values);
                self.characters(&mut block.piece, |byte| {
                    byte == quote
                        || byte == b'\r'
                        || byte == b'\\' && is_double
                        || matches!(byte, b'{' | b'}') && values
                });
            }
        }
        (block.bare, block.folded) = (false, None);
    }

    /// `{VALUE}` in a block. It ends on its line, so nothing behind that is read as a part of
    /// it, whatever it lacks.
    fn value_on_its_line(&mut self, block: &mut Block) {
        let here = self.at;
        self.piece(&mut block.piece, block.from);
        if block.line_ends < here {
            block.line_ends = self.line_ends(here);
        }
        let before = (self.source, self.bytes);
        let found = self.found.len();
        let (tokens, texts) = (self.out.tokens.len(), self.out.texts.len());
        let (comments, slashes) = (self.out.comments.len(), self.slashes.len());
        self.source = &before.0[..block.line_ends];
        self.bytes = &before.1[..block.line_ends];
        let is_closed = self.value_in_braces(block.bare);
        (self.source, self.bytes) = before;
        if !is_closed {
            self.out.tokens.truncate(tokens);
            self.out.texts.truncate(texts);
            self.out.comments.truncate(comments);
            self.slashes.truncate(slashes);
            let inside = self.found.take_after(found);
            // Where a text in it has no end, that is why its brace was not found.
            if let Some(why) = inside.into_iter().find(|found| found.level == Level::Error) {
                self.found(why);
            } else {
                let message = "a value in the braces of a text block ends on its line";
                let found = Found::syntax(Span::new(here, here + 1), message);
                self.found(found.hint("`let` gives a longer one a name first"));
            }
            block.left_open = true;
            self.at = block.line_ends;
        }
        block.from = self.at;
    }
}

/// How many spaces and tabs stand at the head of some bytes.
fn white(bytes: &[u8]) -> usize {
    let found = bytes.iter().position(|byte| !matches!(byte, b' ' | b'\t'));
    found.unwrap_or(bytes.len())
}

/// So many of something, in words.
fn counted_of(many: usize, one: &str, more: &str) -> String {
    format!("{many} {}", if many == 1 { one } else { more })
}

/// A margin in words.
fn said(margin: &str) -> String {
    if margin.contains('\t') && margin.contains(' ') {
        let shown = margin.replace('\t', "\\t");
        return format!("`{shown}`, with each tab as `\\t`");
    }
    if margin.contains('\t') {
        counted_of(margin.len(), "tab", "tabs")
    } else {
        counted_of(margin.len(), "space", "spaces")
    }
}

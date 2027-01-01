//! The first part of the reader: the bytes of a file become tokens.
//!
//! A token knows where it stands and whether it begins its line, which is all that the
//! grammar asks of lines (RFC 0017, "The language: its text"). Texts are read here, with
//! their escapes, and a text with values becomes the tokens of its parts.

use crate::finding::{Code, Found, Kept, Level};
use crate::span::Span;
use std::borrow::Cow;

/// A mark of the language, or one of another language that a finding names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    /// `==`
    Equal,
    /// `!=`
    NotEqual,
    /// `<`
    Less,
    /// `<=`
    LessEqual,
    /// `>`
    Greater,
    /// `>=`
    GreaterEqual,
    /// `??`
    Default,
    /// `=>`
    Arrow,
    /// `=`
    Is,
    /// `+=`
    Add,
    /// `-=`, `*=`, `/=` or `%=`, which the language does not have: the operator before `=`.
    Other(u8),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    /// `(`
    RoundOpen,
    /// `)`
    RoundClose,
    /// `[`
    SquareOpen,
    /// `]`
    SquareClose,
    /// `{`
    CurlyOpen,
    /// `}`
    CurlyClose,
    Comma,
    Colon,
    Semicolon,
    Dot,
    /// `|`, between the texts of a type.
    Bar,
    /// `&&`, which is `and`.
    AndAnd,
    /// `||`, which is `or`.
    OrOr,
    /// `!`, which is `not`.
    Bang,
}

/// What a token is. A word is not yet a word of the language or a name: the grammar
/// says that by its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Word,
    /// A number without a point.
    Int,
    /// A number with a point.
    Num,
    /// A number with its unit directly after it.
    Duration,
    /// A text in quotes, read: the number of its text in [`Lexed::texts`].
    Text(u32),
    /// Bytes, `x` with a text directly after it: the number of the text of their digits, two
    /// for each and nothing else.
    Bytes(u32),
    /// A pattern, `re` with a text directly after it, as it is written.
    Pattern(u32),
    /// `f"`, `f'` or `f` before three of them, the start of a text with values.
    TextOpen,
    /// A piece of a text with values that is plain text.
    TextPiece(u32),
    /// `{` in a text with values: the tokens of a value follow. With `true` nothing but
    /// white space stands before it on its line of a text block: the later lines of the
    /// value then get that white space.
    ValueOpen(bool),
    /// The `}` that ends such a value.
    ValueClose,
    /// The quotes that end a text with values.
    TextClose,
    Mark(Mark),
    /// The end of the file.
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Token {
    pub(crate) kind: Kind,
    pub(crate) span: Span,
    /// The line on which it begins, from 1.
    pub(crate) line: u32,
    /// Whether it is the first token of its line. An operator that needs a value before
    /// it goes on with the line above, and is never the first.
    pub(crate) first: bool,
}

/// A line that holds a comment and nothing else.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Comment {
    /// The line, from 1.
    pub(crate) line: u32,
    /// The text after `#`.
    pub(crate) span: Span,
}

#[derive(Debug)]
pub(crate) struct Lexed {
    /// The tokens, of which the last is [`Kind::End`].
    pub(crate) tokens: Vec<Token>,
    pub(crate) texts: Vec<String>,
    pub(crate) comments: Vec<Comment>,
    pub(crate) findings: Vec<Found>,
    /// Whether every error that was found, kept or not, carries its fix: the tokens are
    /// then those of the text with the fixes put in.
    pub(crate) whole: bool,
}

/// The units of a duration, with their length in milliseconds.
pub(crate) const UNITS: [(&str, i64); 5] = [
    ("ms", 1),
    ("s", 1_000),
    ("m", 60_000),
    ("h", 3_600_000),
    ("d", 86_400_000),
];

/// How bytes are written, as a hint says it.
const OF_BYTES: &str = "x\"89 50 4e 47\" has two hexadecimal digits for each byte; utf8.encode(\"…\") gives the bytes of a text";

/// How a text is written inside the braces of another, as a hint says it.
const OF_SLASHES: &str =
    "what stands in the braces is written as anywhere else: f\"{join(names, \", \")}\"";

/// How deep a text with values may stand inside the value of another.
const DEPTH: u32 = 64;

impl<'a> Lexer<'a> {
    fn at_the_start_of(source: &'a str) -> Self {
        Lexer {
            source,
            bytes: source.as_bytes(),
            at: 0,
            line: 1,
            first: true,
            alone: true,
            depth: 0,
            begun: 1,
            open_left: 8,
            slashes: Vec::new(),
            out: Lexed {
                tokens: Vec::new(),
                texts: Vec::new(),
                comments: Vec::new(),
                findings: Vec::new(),
                whole: true,
            },
            found: Kept::default(),
        }
    }
}

/// The byte of the `}` that ends a value which the text begins with, as the value of
/// a text with values ends: braces inside the value are counted, and one inside a
/// text or after `#` is none. Nothing where the text has no such `}`. The text is
/// read up to that byte and no further.
pub(crate) fn closes(source: &str) -> Option<usize> {
    closes_of(source, Span::MOST)
}

/// [`closes`] with the most bytes of a text that is read, which a test makes small.
fn closes_of(source: &str, most: usize) -> Option<usize> {
    if source.len() > most {
        return None;
    }
    let mut lexer = Lexer::at_the_start_of(source);
    lexer.tokens(true).then_some(lexer.at)
}

impl Token {
    /// Whether what stands behind it is inside it, up to a token that ends that, or whether it
    /// is such an end.
    pub(crate) const fn opens(&self) -> Option<bool> {
        match self.kind {
            Kind::Mark(Mark::RoundOpen | Mark::SquareOpen | Mark::CurlyOpen)
            | Kind::TextOpen
            | Kind::ValueOpen(_) => Some(true),
            Kind::Mark(Mark::RoundClose | Mark::SquareClose | Mark::CurlyClose)
            | Kind::TextClose
            | Kind::ValueClose => Some(false),
            _ => None,
        }
    }
}

/// Where a mark stands between two values, with the comments between them passed over.
pub(crate) fn mark_between(source: &str, before: Span, after: Span, mark: &str) -> Option<Span> {
    let between = source.get(before.end as usize..after.start as usize)?;
    let mut at = 0;
    while at < between.len() {
        let rest = &between[at..];
        if rest.starts_with('#') {
            at += rest.find('\n').unwrap_or(rest.len());
        } else if rest.starts_with(mark) {
            let start = before.end as usize + at;
            return Some(Span::new(start, start + mark.len()));
        } else {
            at += rest.chars().next().map_or(1, char::len_utf8);
        }
    }
    None
}

/// The tokens of a text. Of a text that has more bytes than a span tells
/// ([`Span::MOST`]) nothing is read: a finding says so, and the one token is the
/// end.
pub(crate) fn lex(source: &str) -> Lexed {
    lex_of(source, Span::MOST)
}

/// [`lex`] with the most bytes that are read, which a test makes small.
fn lex_of(source: &str, most: usize) -> Lexed {
    let mut lexer = Lexer::at_the_start_of(source);
    let read = source.len() <= most;
    if read {
        // The mark that some editors put at the head of a file of UTF-8.
        if source.starts_with('\u{feff}') {
            lexer.at = '\u{feff}'.len_utf8();
        }
        lexer.tokens(false);
    } else {
        let over = format!("the text is over {most} bytes, the most that is read");
        lexer.found(Found::syntax(Span::default(), over));
    }
    let end = if read { source.len() } else { 0 };
    let end = Span::new(end, end);
    let line = lexer.line;
    lexer.out.tokens.push(Token {
        kind: Kind::End,
        span: end,
        line,
        first: true,
    });
    lexer.out.findings = lexer.found.in_order();
    lexer.out
}

struct Lexer<'a> {
    source: &'a str,
    bytes: &'a [u8],
    at: usize,
    line: u32,
    /// Whether the next token is the first of its line.
    first: bool,
    /// Whether nothing but white space stood on this line so far.
    alone: bool,
    depth: u32,
    /// The line on which the token that is being read began.
    begun: u32,
    /// How many more texts without an end the reader goes on after.
    open_left: u8,
    /// The backslashes before quotes in the braces of the text with values that is being
    /// read, whose first tells of them all.
    slashes: Vec<usize>,
    out: Lexed,
    /// The findings, which go into `out` when the text is read.
    found: Kept,
}

pub(crate) mod block;

/// A text whose end is not there, told of at its first quote with what stands before it.
fn unclosed(start: usize, quote: usize, message: &str) -> Found {
    Found::syntax(Span::new(start, start + quote), message)
}

/// Whether a text is one word, as a name is written: with the letters a to z, small or
/// large, digits and `_`, and no digit first. A word of the language is such a word as
/// well: whether it may be a name where it stands is the reader's to say.
pub fn is_word(text: &str) -> bool {
    let mut bytes = text.bytes();
    bytes
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

impl Lexer<'_> {
    fn peek(&self, ahead: usize) -> u8 {
        self.bytes.get(self.at + ahead).copied().unwrap_or(0)
    }

    fn found(&mut self, found: Found) {
        self.out.whole &= found.level == Level::Warning || found.fix.is_some();
        self.found.keep(found);
    }

    fn push(&mut self, kind: Kind, start: usize) {
        let goes_on = match kind {
            Kind::Mark(mark) => leads(mark),
            Kind::Word => {
                matches!(
                    &self.source[start..self.at],
                    "and" | "or" | "in" | "starts" | "ends" | "matches"
                )
            }
            _ => false,
        };
        // A text may hold line ends: the token is of the line on which it begins.
        let (span, line) = (Span::new(start, self.at), self.begun.min(self.line));
        self.out.tokens.push(Token {
            kind,
            span,
            line,
            first: self.first && !goes_on,
        });
        self.begun = u32::MAX;
        self.first = false;
        self.alone = false;
    }

    fn text(&mut self, text: String) -> u32 {
        self.out.texts.push(text);
        self.out.texts.len() as u32 - 1
    }

    fn line_end(&mut self) {
        self.at += 1;
        self.line += 1;
        self.first = true;
        self.alone = true;
    }

    /// Makes tokens to the end of the file, or, inside a text with values, to the `}`
    /// that ends the value. It says whether it found that `}`.
    fn tokens(&mut self, inside: bool) -> bool {
        let mut curly = 0u32;
        while self.at < self.bytes.len() {
            let start = self.at;
            let b = self.bytes[start];
            self.begun = self.line;
            match b {
                b'\n' => self.line_end(),
                b'\r' if self.returns_alone(0) => self.lone_return(),
                b' ' | b'\t' | b'\r' => self.at += 1,
                b'#' => self.comment(),
                b'"' | b'\'' if self.are_three() => self.block(start, false),
                b'"' => self.double(start),
                b'\'' => self.single(start),
                b'0'..=b'9' => self.number(start),
                b'a'..=b'z' | b'A'..=b'Z' | b'_' => self.word(start),
                b'\\' if inside && matches!(self.peek(1), b'"' | b'\'') => self.slashed(start),
                b'{' if inside => {
                    curly += 1;
                    self.at += 1;
                    self.push(Kind::Mark(Mark::CurlyOpen), start);
                }
                b'}' if inside => {
                    if curly == 0 {
                        return true;
                    }
                    curly -= 1;
                    self.at += 1;
                    self.push(Kind::Mark(Mark::CurlyClose), start);
                }
                _ => self.mark(start),
            }
        }
        false
    }

    /// Whether a carriage return stands `ahead`, with no line feed after it.
    fn returns_alone(&self, ahead: usize) -> bool {
        self.peek(ahead) == b'\r' && self.peek(ahead + 1) != b'\n'
    }

    /// A carriage return that no line feed follows, outside a text in quotes. An
    /// editor shows the end of a line there: what stood behind it in a comment would
    /// be shown as a line of steps, which no reader took. So it is told of, and read
    /// as its fix has it, as the end of the line.
    fn lone_return(&mut self) {
        self.found(
            Found::syntax(
                Span::new(self.at, self.at + 1),
                "a carriage return without a line feed ends no line",
            )
            .hint("an editor shows the end of a line here")
            .fix("\n"),
        );
        self.line_end();
    }

    fn comment(&mut self) {
        let start = self.at + 1;
        while self.at < self.bytes.len() && self.bytes[self.at] != b'\n' && !self.returns_alone(0) {
            self.at += 1;
        }
        if self.alone {
            self.out.comments.push(Comment {
                line: self.line,
                span: Span::new(start, self.at),
            });
        }
    }

    fn word(&mut self, start: usize) {
        while matches!(self.peek(0), b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_') {
            self.at += 1;
        }
        if !matches!(self.peek(0), b'"' | b'\'') {
            return self.push(Kind::Word, start);
        }
        match (&self.source[start..self.at], self.peek(0)) {
            ("f", b'"' | b'\'') if self.are_three() => self.block(start, true),
            ("f", b'"' | b'\'') => self.with_values(start),
            ("re" | "x", b'"' | b'\'') if self.are_three() => self.block_of_no_text(start),
            ("re", b'"' | b'\'') => self.pattern(start),
            ("x", b'"') => self.hexadecimal(start),
            _ => self.touches(start),
        }
    }

    /// A word that touches a quote, as `f`, `x` and `re` alone may: a later version can
    /// then read another word there, and no file changes. After a word of the grammar
    /// nothing but a space is missing. Any other may be the action of a step, or what
    /// another language writes before a text, so nothing is put right by itself.
    fn touches(&mut self, start: usize) {
        let source = self.source;
        let (span, word) = (Span::new(start, self.at), &source[start..self.at]);
        if WORDS.contains(&word) || VALUE_WORDS.contains(&word) {
            let message = format!("`{word}` stands directly before a quote");
            let found = Found::syntax(span, message)
                .hint("a space stands between a word and a text")
                .fix(format!("{word} "));
            self.found(found);
            self.push(Kind::Word, start);
            return;
        }
        let found = if word == "x" {
            let quote = Span::new(self.at, self.at + 1);
            Found::syntax(quote, "bytes are written in double quotes").hint(OF_BYTES)
        } else {
            let message =
                format!("`{word}` directly before a quote begins no text of this language");
            let meant = match word {
                "b" => {
                    "utf8.encode(\"…\") gives the bytes of a text, and x\"89 50\" is bytes in hexadecimal digits"
                }
                _ => "a text in single quotes is taken as it is, and a pattern is re\"…\"",
            };
            Found::syntax(span, message).hint(format!(
                "with a space after it, `{word}` is a word of its own, as the action of a step is; {meant}"
            ))
        };
        self.found(found);
        // It is read as what it most likely is, so that nothing else is told of it:
        // the action where a step may begin, and a part of the text elsewhere.
        if self.may_begin_a_step() {
            self.push(Kind::Word, start);
        }
    }

    /// Whether a word here may begin a step, or go on the name that begins one: by the
    /// token before it and by the line.
    fn may_begin_a_step(&self) -> bool {
        let Some(before) = self.out.tokens.last() else {
            return true;
        };
        match before.kind {
            Kind::Mark(Mark::CurlyOpen | Mark::CurlyClose | Mark::Semicolon | Mark::Dot) => true,
            Kind::Mark(Mark::RoundClose | Mark::SquareClose) => self.first,
            Kind::Mark(_) => false,
            _ => self.first,
        }
    }

    fn number(&mut self, start: usize) {
        if self.peek(0) == b'0' && matches!(self.peek(1), b'x' | b'o' | b'b' | b'X' | b'O' | b'B') {
            return self.in_a_base(start);
        }
        self.digits();
        let mut kind = Kind::Int;
        if self.peek(0) == b'.' && self.peek(1).is_ascii_digit() {
            self.at += 1;
            self.digits();
            kind = Kind::Num;
        }
        let unit = self.at;
        while matches!(self.peek(0), b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_') {
            self.at += 1;
        }
        let after = &self.source[unit..self.at];
        if after.is_empty() {
            if kind == Kind::Int {
                self.leading_zero(start);
            }
            self.push(kind, start);
        } else if UNITS.iter().any(|&(name, _)| name == after) {
            self.push(Kind::Duration, start);
        } else {
            let found = Found::syntax(
                Span::new(unit, self.at),
                format!("`{after}` directly after a number is no unit of a duration"),
            );
            let found = match after.as_bytes()[0] {
                b'_' => found.hint("a `_` in a number stands between two digits: 1_000_000"),
                b'e' | b'E' => found.hint("a number is written in decimal, without an exponent"),
                _ => found.hint("the units are ms, s, m, h and d: 200ms, 30s, 10m, 2h, 1d"),
            };
            self.found(found);
            self.at = unit;
            self.push(kind, start);
            self.at = unit + after.len();
        }
    }

    /// Digits, with a `_` between two of them or not.
    fn digits(&mut self) {
        while self.peek(0).is_ascii_digit()
            || (self.peek(0) == b'_' && self.peek(1).is_ascii_digit())
        {
            self.at += 1;
        }
    }

    /// A whole number in sixteens, in eights or in twos: `0xff`, `0o755`, `0b1010`.
    fn in_a_base(&mut self, start: usize) {
        while matches!(self.peek(0), b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_') {
            self.at += 1;
        }
        let (span, end) = (Span::new(start, self.at), self.at);
        let written = span.of(self.source);
        if based(written).is_none() {
            let small = written.to_ascii_lowercase();
            let found = Found::syntax(span, format!("`{written}` is no number"));
            self.found(if small[1..2] != written[1..2] && based(&small).is_some() {
                found
                    .hint("the letter that says the base of a number is a small one")
                    .fix(format!("0{}{}", &small[1..2], &written[2..]))
            } else {
                found.hint("behind `0x` stand the digits 0 to 9 and a to f, behind `0o` 0 to 7, and behind `0b` 0 and 1, with a `_` between two of them or not")
            });
            // What goes on with the text is given a number that can be read.
            self.at = start + 1;
        }
        self.push(Kind::Int, start);
        self.at = end;
    }

    /// Warns of a whole number with a 0 before it, which is read in tens here and in
    /// eights where the shell and C read it. A number that is nothing but zeros is the
    /// same in both.
    fn leading_zero(&mut self, start: usize) {
        let span = Span::new(start, self.at);
        let written = span.of(self.source);
        let rest = written.trim_start_matches(['0', '_']);
        if !written.starts_with('0') || rest.is_empty() {
            return;
        }
        let found = Found::warning(
            Code::LeadingZero,
            span,
            format!(
                "`{written}` is the number {rest}: a 0 before a number says nothing of its base"
            ),
        );
        self.found(
            if rest
                .bytes()
                .all(|digit| matches!(digit, b'0'..=b'7' | b'_'))
            {
                found.hint(format!(
                    "in eights it is written `0o{rest}`, and in tens `{rest}`"
                ))
            } else {
                found.hint(format!("it is written `{rest}`"))
            },
        );
    }

    /// A text in single quotes, taken as it is.
    fn single(&mut self, start: usize) {
        self.at += 1;
        let from = self.at;
        let Some(length) = self.source[from..].find('\'') else {
            return self.open_text(
                start,
                unclosed(start, 1, "a text in single quotes is not closed"),
            );
        };
        let text = &self.source[from..from + length];
        self.line += text.bytes().filter(|&b| b == b'\n').count() as u32;
        self.at = from + length + 1;
        if is_raw_escape(text) {
            self.found(
                Found::warning(
                    Code::RawEscape,
                    Span::new(start, self.at),
                    format!(
                        "'{text}' is these characters as they are: single quotes read no backslash"
                    ),
                )
                .hint(format!("\"{text}\", in double quotes, reads the escapes")),
            );
        }
        let text = self.text(text.to_owned());
        self.push(Kind::Text(text), start);
    }

    /// A text in double quotes, with its escapes read.
    fn double(&mut self, start: usize) {
        self.at += 1;
        if !self.closes() {
            return self.open_text(
                start,
                unclosed(start, 1, "a text in double quotes is not closed"),
            );
        }
        let mut text = String::new();
        loop {
            match self.peek(0) {
                b'"' => break,
                b'\\' => self.escape(&mut text),
                _ => self.characters(&mut text, |byte| matches!(byte, b'"' | b'\\')),
            }
        }
        self.at += 1;
        let text = self.text(text);
        self.push(Kind::Text(text), start);
    }

    /// Whether the text in double quotes that goes on here has its closing quote.
    fn closes(&self) -> bool {
        let mut at = self.at;
        while at < self.bytes.len() {
            match self.bytes[at] {
                b'"' => return true,
                b'\\' => at += 2,
                _ => at += 1,
            }
        }
        false
    }

    /// A text that has no end: the finding stands at its quote, and the reader goes on
    /// after the line on which it began. A file with several such texts is read no
    /// further, since each of them was looked for to the end of the file.
    fn open_text(&mut self, start: usize, found: Found) {
        self.found(found);
        self.at = start
            + self.source[start..]
                .find('\n')
                .unwrap_or(self.source.len() - start);
        let text = self.text(String::new());
        self.push(Kind::Text(text), start);
        self.open_left = self.open_left.saturating_sub(1);
        if self.open_left == 0 {
            self.at = self.bytes.len();
        }
    }

    /// The characters of a text up to a byte that `ends` them, with the first of them
    /// whatever it is.
    fn characters(&mut self, text: &mut String, ends: impl Fn(u8) -> bool) {
        let left = &self.bytes[self.at..];
        // Each byte that ends them is a character of its own, as a line feed is.
        let plain = left.iter().position(|byte| *byte == b'\n' || ends(*byte));
        let plain = plain.unwrap_or(left.len());
        if plain == 0 {
            return self.character(text);
        }
        text.push_str(&self.source[self.at..self.at + plain]);
        self.at += plain;
    }

    /// One character of a text that is no escape, a line end among them.
    fn character(&mut self, text: &mut String) {
        let c = self.source[self.at..].chars().next().unwrap_or('\0');
        if c == '\n' {
            self.line += 1;
        }
        text.push(c);
        self.at += c.len_utf8().max(1);
    }

    /// A backslash in a text in double quotes, and what follows it.
    fn escape(&mut self, text: &mut String) {
        let start = self.at;
        self.at += 1;
        match self.peek(0) {
            b'"' => text.push('"'),
            b'\\' => text.push('\\'),
            b'n' => text.push('\n'),
            b'r' => text.push('\r'),
            b't' => text.push('\t'),
            b'u' if self.peek(1) == b'{' => return self.unicode(start, text),
            b'\n' | b'\r' => {
                self.found(
                    Found::syntax(
                        Span::new(start, start + 1),
                        "a backslash at the end of a line is no escape",
                    )
                    .hint(
                        "a text goes on over lines as it is written, and \\n is the end of a line",
                    )
                    .fix(""),
                );
                return;
            }
            other => {
                let shown = self.source[self.at..]
                    .chars()
                    .next()
                    .map_or(String::new(), String::from);
                let found = Found::syntax(
                    Span::new(start, self.at + shown.len()),
                    format!("`\\{shown}` is no escape of a text in double quotes"),
                );
                let found = match other {
                    b'e' => found.fix("\\u{1b}"),
                    b'0' if !self.peek(1).is_ascii_digit() => found.fix("\\u{0}"),
                    b'a' => found.fix("\\u{7}"),
                    b'\'' | b'{' | b'}' | b'$' | b'`' => found.fix(shown.clone()),
                    _ => found.hint("the escapes are \\\", \\\\, \\n, \\r, \\t and \\u{HEX}"),
                };
                self.found(found);
                // What follows is read as itself, so that the text goes on to its quote.
                if other != b'"' && self.at < self.bytes.len() {
                    return self.character(text);
                }
                return;
            }
        }
        self.at += 1;
    }

    /// `\u{HEX}`, with one to six digits.
    fn unicode(&mut self, start: usize, text: &mut String) {
        self.at += 2;
        let digits = self.at;
        while self.peek(0).is_ascii_hexdigit() {
            self.at += 1;
        }
        let written = &self.source[digits..self.at];
        let character = u32::from_str_radix(written, 16)
            .ok()
            .and_then(char::from_u32);
        if self.peek(0) == b'}' && (1..=6).contains(&written.len()) && character.is_some() {
            self.at += 1;
            text.extend(character);
        } else {
            if self.peek(0) == b'}' {
                self.at += 1;
            }
            self.found(
                Found::syntax(Span::new(start, self.at), "this is no character of Unicode")
                    .hint("\\u{HEX} takes one to six digits of base 16, as \\u{1b} and \\u{1F600}"),
            );
        }
    }

    /// A pattern: `re` with a text directly after it, taken as it is. A backslash keeps
    /// the character after it, so a quote after one does not end the pattern.
    fn pattern(&mut self, start: usize) {
        let quote = self.peek(0);
        self.at += 1;
        let from = self.at;
        loop {
            match self.peek(0) {
                b if b == quote => break,
                // A carriage return alone is where the line ends, as its fix has it.
                b'\n' | b'\r' | 0 if self.peek(0) != b'\r' || self.returns_alone(0) => {
                    self.found(
                        Found::syntax(
                            Span::new(start, from),
                            "a pattern is not closed on its line",
                        )
                        .hint("a quote inside a pattern is written with a backslash before it"),
                    );
                    let pattern = self.text(self.source[from..self.at].to_owned());
                    return self.push(Kind::Pattern(pattern), start);
                }
                b'\\' if !matches!(self.peek(1), b'\n' | 0) && !self.returns_alone(1) => {
                    self.at += 1;
                    self.at += self.source[self.at..]
                        .chars()
                        .next()
                        .map_or(1, char::len_utf8);
                }
                _ => {
                    self.at += self.source[self.at..]
                        .chars()
                        .next()
                        .map_or(1, char::len_utf8)
                }
            }
        }
        let pattern = self.text(self.source[from..self.at].to_owned());
        self.at += 1;
        self.push(Kind::Pattern(pattern), start);
    }

    /// Bytes: `x` with hexadecimal digits in double quotes directly after it, two for each
    /// byte, and white space between the bytes.
    fn hexadecimal(&mut self, start: usize) {
        self.at += 1;
        let mut digits = String::new();
        let is_digit = |byte: u8| byte.is_ascii_hexdigit();
        loop {
            match (self.peek(0), self.peek(1)) {
                (b'"', _) => break,
                (b' ' | b'\t', _) => self.at += 1,
                (b'\r', b'\n') => self.at += 1,
                (b'\n', _) => {
                    self.at += 1;
                    self.line += 1;
                }
                (one, other) if is_digit(one) && is_digit(other) => {
                    digits.push_str(&self.source[self.at..self.at + 2]);
                    self.at += 2;
                }
                _ if self.at >= self.bytes.len() => {
                    self.line = self.begun;
                    return self.open_text(
                        start,
                        unclosed(start, 2, "the quotes of bytes are not closed"),
                    );
                }
                (one, _) => {
                    self.no_byte(is_digit(one));
                    break;
                }
            }
        }
        self.at += 1;
        let digits = self.text(digits);
        self.push(Kind::Bytes(digits), start);
    }

    /// What stands here among bytes is none: a digit without another, or no digit. The reader
    /// goes on at the quote behind it, or at the end of the line where there is none.
    fn no_byte(&mut self, is_digit: bool) {
        let left = &self.source[self.at..];
        let one = left.chars().next().map_or(0, char::len_utf8);
        let message = if is_digit {
            "a byte is two hexadecimal digits, and this is one".to_owned()
        } else {
            format!("`{}` is no hexadecimal digit", left[..one].escape_debug())
        };
        let span = Span::new(self.at, self.at + one);
        self.found(Found::syntax(span, message).hint(OF_BYTES));
        // One place before the line ends, since the quote is passed over.
        let ends = left.find(['"', '\n']).unwrap_or(left.len());
        let is_closed = left[ends..].starts_with('"');
        self.at += if is_closed {
            ends
        } else {
            ends.saturating_sub(1)
        };
    }

    /// A text with values: `f` with a text in quotes directly after it. Its plain pieces and
    /// the tokens of its values follow one another, between [`Kind::TextOpen`] and
    /// [`Kind::TextClose`].
    fn with_values(&mut self, start: usize) {
        let out = &self.out;
        let before = (
            out.tokens.len(),
            out.texts.len(),
            self.found.len(),
            out.comments.len(),
        );
        let (line, first) = (self.line, self.first);
        let slashes = self.slashes.len();
        let quote = self.peek(0);
        self.at += 1;
        if self.pieces(start, quote) {
            self.slashes_told();
            return;
        }
        // What was read to the end of the file was no part of this text: it is read again
        // from the next line.
        let (tokens, texts, findings, comments) = before;
        self.out.tokens.truncate(tokens);
        self.out.texts.truncate(texts);
        self.found.truncate(findings);
        self.out.comments.truncate(comments);
        (self.line, self.first) = (line, first);
        let of_slashes = self.slashes.len() > slashes;
        self.slashes.truncate(slashes);
        let mut found = unclosed(start, 2, "a text with values is not closed");
        if of_slashes {
            found = found.hint(OF_SLASHES);
        }
        self.open_text(start, found);
    }

    /// A text inside the braces of a text with values whose quotes have a backslash before
    /// them, as other languages want it there. It is read as the text that it is without
    /// them, so that nothing behind it is told of.
    fn slashed(&mut self, start: usize) {
        let quote = self.peek(1);
        self.slashes.push(start);
        self.at += 2;
        let from = self.at;
        let mut at = from;
        // Its end is the next of these quotes, with a backslash or without one.
        let end = loop {
            match self.bytes.get(at) {
                Some(b'\\') if self.bytes.get(at + 1) == Some(&quote) => break Some((at, at + 2)),
                Some(b'\\') => at += 2,
                Some(b'\n') | None => break None,
                Some(byte) if *byte == quote => break Some((at, at + 1)),
                Some(_) => at += 1,
            }
        };
        let Some((end, behind)) = end else {
            // Without the backslash it is a quote as any other.
            self.at = start + 1;
            return;
        };
        if behind - end == 2 {
            self.slashes.push(end);
        }
        // What stands directly before it is a part of the text, as the `f` of `f\"{a}\"`.
        let word = (self.out.tokens.last()).filter(|last| last.span.end as usize == start);
        let is_taken = word.is_some_and(|word| matches!(word.kind, Kind::Word));
        if is_taken {
            self.out.tokens.pop();
        }
        let mut text = String::new();
        if quote == b'"' && !is_taken {
            while self.at < end {
                match self.peek(0) {
                    b'\\' => self.escape(&mut text),
                    _ => self.characters(&mut text, |byte| matches!(byte, b'"' | b'\\')),
                }
            }
        } else {
            text.push_str(&self.source[from..end]);
        }
        self.at = behind;
        let text = self.text(text);
        self.push(Kind::Text(text), start);
    }

    /// Tells of the backslashes before quotes in the braces of a text, at the first of them.
    /// The fix takes them all away. A text in the braces of another leaves it to that one.
    fn slashes_told(&mut self) {
        if self.depth > 0 {
            return;
        }
        let slashes = std::mem::take(&mut self.slashes);
        let (Some(first), Some(last)) = (slashes.first(), slashes.last()) else {
            return;
        };
        let mut without = String::with_capacity(last - first);
        for two in slashes.windows(2) {
            without.push_str(&self.source[two[0] + 1..two[1]]);
        }
        let message = "a quote in the braces of a text has no backslash before it";
        self.found(
            Found::syntax(Span::new(*first, last + 1), message)
                .hint(OF_SLASHES)
                .fix(without),
        );
    }

    /// The pieces of a text with values, to its closing quote. It says whether the text
    /// has one.
    fn pieces(&mut self, start: usize, quote: u8) -> bool {
        self.push(Kind::TextOpen, start);
        let mut piece = String::new();
        let mut from = self.at;
        let is_double = quote == b'"';
        let mut raw = None;
        loop {
            let here = self.at;
            match (self.peek(0), self.peek(1)) {
                (0, _) if self.at >= self.bytes.len() => return false,
                (b, _) if b == quote => break,
                (b'\\', _) if is_double => self.escape(&mut piece),
                // In single quotes it is a backslash, and one that was most likely meant as
                // the beginning of an escape is told of once.
                (b'\\', next) => {
                    let is_word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
                    if matches!(next, b'n' | b'r' | b't') && !is_word(self.peek(2)) {
                        raw = raw.or(Some(here));
                    }
                    piece.push('\\');
                    self.at += 1;
                }
                (b'{', b'{') => {
                    piece.push('{');
                    self.at += 2;
                }
                (b'}', b'}') => {
                    piece.push('}');
                    self.at += 2;
                }
                (b'}', _) => {
                    self.lone_brace(&mut piece);
                }
                (b'{', _) => {
                    self.piece(&mut piece, from);
                    if !self.value_in_braces(false) {
                        return false;
                    }
                    from = self.at;
                }
                _ => self.characters(&mut piece, |byte| {
                    matches!(byte, 0 | b'\\' | b'{' | b'}') || byte == quote
                }),
            }
        }
        self.piece(&mut piece, from);
        self.at += 1;
        self.push(Kind::TextClose, self.at - 1);
        if let Some(at) = raw {
            let escape = Span::new(at, at + 2);
            let written = escape.of(self.source);
            let message = format!(
                "`{written}` is these characters as they are: single quotes read no backslash"
            );
            self.found(Found::warning(Code::RawEscape, escape, message).hint(format!(
                "f\"…\", in double quotes, reads the escape; f\"…\\{written}…\" and a text block f\'\'\' have the two characters"
            )));
        }
        true
    }

    /// A `}` in a text with values that no `{` opens.
    fn lone_brace(&mut self, piece: &mut String) {
        let span = Span::new(self.at, self.at + 1);
        self.found(Found::syntax(span, "a single `}` in a text with values").fix("}}"));
        piece.push('}');
        self.at += 1;
    }

    /// `{VALUE}` in a text with values: whether the brace that ends it is there.
    fn value_in_braces(&mut self, is_aligned: bool) -> bool {
        let here = self.at;
        self.at += 1;
        self.push(Kind::ValueOpen(is_aligned), here);
        if self.depth >= DEPTH {
            return false;
        }
        self.depth += 1;
        let closed = self.tokens(true);
        self.depth -= 1;
        if closed {
            self.at += 1;
            self.push(Kind::ValueClose, self.at - 1);
        }
        closed
    }

    /// Ends a plain piece of a text with values, if it holds anything.
    fn piece(&mut self, piece: &mut String, from: usize) {
        if !piece.is_empty() {
            let text = self.text(std::mem::take(piece));
            let (span, line) = (Span::new(from, self.at), self.line);
            self.out.tokens.push(Token {
                kind: Kind::TextPiece(text),
                span,
                line,
                first: false,
            });
        }
    }

    fn mark(&mut self, start: usize) {
        let two = match (self.peek(0), self.peek(1)) {
            (b'=', b'=') => Some(Mark::Equal),
            (b'!', b'=') => Some(Mark::NotEqual),
            (b'<', b'=') => Some(Mark::LessEqual),
            (b'>', b'=') => Some(Mark::GreaterEqual),
            (b'?', b'?') => Some(Mark::Default),
            (b'=', b'>') => Some(Mark::Arrow),
            (b'+', b'=') => Some(Mark::Add),
            (operator @ (b'-' | b'*' | b'/' | b'%'), b'=') => Some(Mark::Other(operator)),
            (b'&', b'&') => Some(Mark::AndAnd),
            (b'|', b'|') => Some(Mark::OrOr),
            _ => None,
        };
        if let Some(mark) = two {
            self.at += 2;
            return self.push(Kind::Mark(mark), start);
        }
        let one = match self.peek(0) {
            b'<' => Mark::Less,
            b'>' => Mark::Greater,
            b'=' => Mark::Is,
            b'+' => Mark::Plus,
            b'-' => Mark::Minus,
            b'*' => Mark::Star,
            b'/' => Mark::Slash,
            b'%' => Mark::Percent,
            b'(' => Mark::RoundOpen,
            b')' => Mark::RoundClose,
            b'[' => Mark::SquareOpen,
            b']' => Mark::SquareClose,
            b'{' => Mark::CurlyOpen,
            b'}' => Mark::CurlyClose,
            b',' => Mark::Comma,
            b':' => Mark::Colon,
            b';' => Mark::Semicolon,
            b'.' => Mark::Dot,
            b'|' => Mark::Bar,
            b'!' => Mark::Bang,
            _ => return self.stray(start),
        };
        self.at += 1;
        self.push(Kind::Mark(one), start);
    }

    /// A character that begins no token. It is told of and left out.
    fn stray(&mut self, start: usize) {
        let c = self.source[start..].chars().next().unwrap_or('\0');
        self.at += c.len_utf8().max(1);
        let span = Span::new(start, self.at);
        let found = if c.is_whitespace() {
            Found::syntax(
                span,
                format!("the space U+{:04X} is not the plain one", c as u32),
            )
            .fix(" ")
        } else if c.is_alphabetic() {
            Found::syntax(
                span,
                format!("`{c}` begins no word: a name is written with a to z, digits and `_`"),
            )
            .hint("a text in quotes holds any character")
        } else {
            match c {
                '“' | '”' => {
                    Found::syntax(span, format!("`{c}` is no quote of the language")).fix("\"")
                }
                '‘' | '’' => {
                    Found::syntax(span, format!("`{c}` is no quote of the language")).fix("'")
                }
                '&' => Found::syntax(span, "`&` is no mark of the language")
                    .hint("`and` joins two conditions, and `bit.and(a, b)` has the bits of both numbers"),
                '^' => Found::syntax(span, "`^` is no mark of the language").hint(
                    "`pow(x, 2)` is a power, and `bit.xor(a, b)` has the bits of one of two numbers",
                ),
                '~' => Found::syntax(span, "`~` is no mark of the language")
                    .hint("`bit.not(x)` has the bits that a number has not"),
                '?' => Found::syntax(span, "`?` is no mark of the language")
                    .hint("`a ?? b` gives b when a is none or fails; `if c then a else b` chooses"),
                '$' => Found::syntax(span, "`$` is no mark of the language")
                    .hint("a name is read as it is, and f\"{NAME}\" puts its value into a text"),
                '`' => Found::syntax(span, "a backtick is no quote of the language")
                    .hint("a text stands in double or single quotes"),
                '\\' => Found::syntax(span, "a backslash stands only inside a text or a pattern")
                    .hint("a value goes on to the next line after an operator or inside brackets"),
                _ if c.is_control() => Found::syntax(
                    span,
                    format!("the character U+{:04X} is not of the language", c as u32),
                ),
                _ => Found::syntax(span, format!("`{c}` is no mark of the language")),
            }
        };
        self.found(found);
    }
}

/// Whether a mark needs a value before it, so that a line which begins with it goes on
/// with the line above.
const fn leads(mark: Mark) -> bool {
    matches!(
        mark,
        Mark::Plus
            | Mark::Star
            | Mark::Slash
            | Mark::Percent
            | Mark::Default
            | Mark::Equal
            | Mark::NotEqual
            | Mark::Less
            | Mark::LessEqual
            | Mark::Greater
            | Mark::GreaterEqual
            | Mark::AndAnd
            | Mark::OrOr
    )
}

/// Every word that the grammar has as a word of the language. A word of a text that is
/// no name is one of these.
pub(crate) const WORDS: [&str; 56] = [
    "place",
    "pack",
    "lines",
    "use",
    "as",
    "only",
    "let",
    "fn",
    "keep",
    "record",
    "action",
    "on",
    "held",
    "every",
    "mode",
    "single",
    "restart",
    "queue",
    "parallel",
    "when",
    "example",
    "given",
    "gives",
    "fails",
    "keeps",
    "set",
    "if",
    "then",
    "else",
    "for",
    "in",
    "where",
    "take",
    "while",
    "wait",
    "until",
    "up",
    "to",
    "defer",
    "return",
    "stop",
    "break",
    "continue",
    "fail",
    "pass",
    "retry",
    "each",
    "concurrent",
    "and",
    "or",
    "not",
    "starts",
    "ends",
    "matches",
    "true",
    "false",
];

/// The other words of the language, which stand where a value does.
pub(crate) const VALUE_WORDS: [&str; 6] = ["none", "any", "all", "count", "first", "match"];

/// The base that the first two characters of a number say, and its digits.
fn split_base(written: &str) -> Option<(u32, &str)> {
    let base = match written.get(..2)? {
        "0x" => 16,
        "0o" => 8,
        "0b" => 2,
        _ => return None,
    };
    Some((base, &written[2..]))
}

/// The digits of a number that says its base, without the `_` between them, where it
/// has one or more and all of them are of the base.
fn based(written: &str) -> Option<(u32, String)> {
    let (base, digits) = split_base(written)?;
    let sound = digits
        .split('_')
        .all(|group| !group.is_empty() && group.chars().all(|digit| digit.is_digit(base)));
    sound.then(|| (base, digits.replace('_', "")))
}

/// A whole number as a file writes it, in whichever base, where 64 bits hold it. The
/// sign before it is no part of it.
pub(crate) fn whole(written: &str) -> Option<u64> {
    match based(written) {
        Some((base, digits)) => u64::from_str_radix(&digits, base).ok(),
        None => plain(written).parse().ok(),
    }
}

/// A number without the `_` between its digits.
pub(crate) fn plain(written: &str) -> Cow<'_, str> {
    if written.contains('_') {
        Cow::Owned(written.replace('_', ""))
    } else {
        Cow::Borrowed(written)
    }
}

/// Whether a text in single quotes is nothing but `\n`, `\r` and `\t`.
fn is_raw_escape(text: &str) -> bool {
    !text.is_empty()
        && text.len().is_multiple_of(2)
        && text
            .as_bytes()
            .chunks(2)
            .all(|pair| matches!(pair, b"\\n" | b"\\r" | b"\\t"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(source: &str) -> Vec<Kind> {
        let lexed = lex(source);
        assert!(lexed.findings.is_empty(), "{:?}", lexed.findings);
        lexed.tokens.iter().map(|token| token.kind).collect()
    }

    fn messages(source: &str) -> Vec<String> {
        lex(source)
            .findings
            .into_iter()
            .map(|found| found.message)
            .collect()
    }

    #[test]
    fn only_f_and_re_touch_a_quote() {
        assert!(messages(r#"f"a" re"b" re'c' f"{f"d"}""#).is_empty());
        // Every other word is told of, and the words of the grammar with their fix.
        for word in WORDS.iter().chain(&VALUE_WORDS) {
            for quoted in ["\"a\"", "'a'"] {
                let lexed = lex(&format!("{word}{quoted}"));
                assert_eq!(lexed.findings.len(), 1, "{word}{quoted}");
                let fix = lexed.findings[0].fix.as_deref();
                assert_eq!(fix, Some(&*format!("{word} ")), "{word}{quoted}");
                assert!(lexed.whole);
            }
        }
        for word in [
            "b", "r", "u", "rb", "hex", "F", "Re", "f1", "_f", "ff", "out",
        ] {
            for quoted in ["\"a\"", "'a'"] {
                let lexed = lex(&format!("{word}{quoted}"));
                assert_eq!(lexed.findings.len(), 1, "{word}{quoted}");
                let found = &lexed.findings[0];
                assert_eq!(
                    (found.fix.as_deref(), found.span),
                    (None, Span::new(0, word.len()))
                );
                assert!(found.hint.is_some() && !lexed.whole);
            }
        }
        // In the place of a value the text stands for itself. Where a step may begin,
        // the word is the action.
        let shape = |source: &str| -> Vec<Kind> {
            let tokens = lex(source).tokens.into_iter();
            tokens.map(|token| token.kind).collect()
        };
        let (word, text) = (Kind::Word, Kind::Text(0));
        assert_eq!(
            shape("let p = r\"a\""),
            [word, word, Kind::Mark(Mark::Is), text, Kind::End]
        );
        assert_eq!(shape("b\"a\""), [word, text, Kind::End]);
        assert_eq!(
            shape("out.print'a'"),
            [word, Kind::Mark(Mark::Dot), word, text, Kind::End]
        );
        // A quote apart from the word is none that it touches.
        assert_eq!(kinds("b \"a\""), [word, text, Kind::End]);
        assert_eq!(kinds("b\n'a'"), [word, text, Kind::End]);
    }

    /// An offset is of 32 bits. Of a text that has more bytes than those hold
    /// nothing is read, and a finding says so: the bound is tried with a small one,
    /// since a text over the true one is 4 GiB.
    #[test]
    fn a_text_over_the_most_bytes_is_not_read() {
        let lexed = lex_of("let n = 1", 8);
        let kinds: Vec<Kind> = lexed.tokens.iter().map(|token| token.kind).collect();
        assert_eq!(kinds, [Kind::End]);
        assert_eq!(lexed.tokens[0].span, Span::default());
        let said: Vec<&str> = lexed
            .findings
            .iter()
            .map(|found| &found.message[..])
            .collect();
        assert_eq!(said, ["the text is over 8 bytes, the most that is read"]);
        assert!(!lexed.whole);
        // A text of that many bytes is read.
        let lexed = lex_of("let n = 1", 9);
        assert!(lexed.findings.is_empty(), "{:?}", lexed.findings);
        assert_eq!(lexed.tokens.len(), 5);
        assert!(lexed.whole);
        // The end of a value is looked for in no longer text either.
        assert_eq!(closes_of("1 }", 3), Some(2));
        assert_eq!(closes_of("1 }", 2), None);
        assert_eq!(closes("1 }"), Some(2));
        // The bound is what 32 bits hold.
        assert_eq!(Span::MOST, u32::MAX as usize);
    }

    #[test]
    fn words_numbers_and_marks() {
        use Kind::*;
        assert_eq!(
            kinds("let n = 12 + 0.5 ?? 30s"),
            [
                Word,
                Word,
                Mark(super::Mark::Is),
                Int,
                Mark(super::Mark::Plus),
                Num,
                Mark(super::Mark::Default),
                Duration,
                End
            ]
        );
        assert_eq!(
            kinds("a.b[0] != 1.5h"),
            [
                Word,
                Mark(super::Mark::Dot),
                Word,
                Mark(super::Mark::SquareOpen),
                Int,
                Mark(super::Mark::SquareClose),
                Mark(super::Mark::NotEqual),
                Duration,
                End
            ]
        );
    }

    #[test]
    fn a_whole_number_says_its_base() {
        for (written, size) in [
            ("0", 0),
            ("0_0", 0),
            ("1_000_000", 1_000_000),
            ("0x0", 0),
            ("0xff", 255),
            ("0xFf", 255),
            ("0x00ff", 255),
            ("0o755", 493),
            ("0b1010", 10),
            ("0xffff_ffff", 0xffff_ffff),
            ("0b1111_0000", 240),
            ("0xffff_ffff_ffff_ffff", u64::MAX),
            ("18446744073709551615", u64::MAX),
        ] {
            let lexed = lex(written);
            assert_eq!(kinds(written), [Kind::Int, Kind::End], "{written}");
            assert!(lexed.findings.is_empty(), "{written}: {:?}", lexed.findings);
            assert_eq!(whole(written), Some(size), "{written}");
        }
        assert_eq!(whole("0x1_0000_0000_0000_0000"), None);
        assert_eq!(whole("18446744073709551616"), None);
        // A number with a point, and a duration, take `_` as well, and no base.
        assert_eq!(kinds("1_000.000_5"), [Kind::Num, Kind::End]);
        assert_eq!(kinds("1_000ms"), [Kind::Duration, Kind::End]);
    }

    #[test]
    fn what_is_no_number_is_one_token_with_a_finding() {
        // Each with its fix, where nothing else can be meant.
        for (written, fix) in [
            ("0x", None),
            ("0b", None),
            ("0xg", None),
            ("0o8", None),
            ("0b2", None),
            ("0x_ff", None),
            ("0xff_", None),
            ("0xf__f", None),
            ("0b10s", None),
            ("0X", None),
            ("0Xgg", None),
            ("0XFF", Some("0xFF")),
            ("0O755", Some("0o755")),
            ("0B1_0", Some("0b1_0")),
        ] {
            let lexed = lex(written);
            let kinds: Vec<Kind> = lexed.tokens.iter().map(|token| token.kind).collect();
            assert_eq!(kinds, [Kind::Int, Kind::End], "{written}");
            assert_eq!(lexed.findings.len(), 1, "{written}");
            let found = &lexed.findings[0];
            assert_eq!(found.code, Code::Syntax, "{written}");
            assert_eq!(found.fix.as_deref(), fix, "{written}");
            assert_eq!(
                (found.span.start, found.span.end),
                (0, written.len() as u32)
            );
        }
        for written in ["1_", "1__0", "1_x", "0.5_", "1e5", "00x1f"] {
            let lexed = lex(written);
            assert_eq!(lexed.findings.len(), 1, "{written}");
            assert_eq!(lexed.findings[0].code, Code::Syntax, "{written}");
        }
    }

    /// What goes on behind a number in a base is read as what it is: a letter that is
    /// none of ASCII by itself, and `.5` as no part of the number.
    #[test]
    fn what_goes_on_behind_a_number_in_a_base() {
        let read = |written: &str| {
            let lexed = lex(written);
            let kinds: Vec<Kind> = lexed.tokens.iter().map(|token| token.kind).collect();
            let found = lexed
                .findings
                .iter()
                .map(|found| (found.span.start, found.span.end));
            (kinds, found.collect::<Vec<_>>())
        };
        assert_eq!(
            read("0xé"),
            (vec![Kind::Int, Kind::End], vec![(0, 2), (2, 4)])
        );
        assert_eq!(read("0b1é"), (vec![Kind::Int, Kind::End], vec![(3, 5)]));
        let parts = vec![Kind::Int, Kind::Mark(Mark::Dot), Kind::Int, Kind::End];
        assert_eq!(read("0x1.5"), (parts, vec![]));
    }

    #[test]
    fn a_zero_before_a_whole_number_is_warned_of() {
        let hint = |written: &str| {
            let lexed = lex(written);
            assert_eq!(lexed.tokens[0].kind, Kind::Int, "{written}");
            assert_eq!(lexed.findings.len(), 1, "{written}");
            assert_eq!(lexed.findings[0].code, Code::LeadingZero);
            assert_eq!(lexed.findings[0].level, Level::Warning);
            lexed.findings[0].hint.clone().expect("a hint")
        };
        assert_eq!(
            hint("0755"),
            "in eights it is written `0o755`, and in tens `755`"
        );
        assert_eq!(
            hint("00_7"),
            "in eights it is written `0o7`, and in tens `7`"
        );
        assert_eq!(hint("08"), "it is written `8`");
        assert_eq!(whole("0755"), Some(755));
        for written in ["0", "00", "0_0", "0.5", "00.5", "05s", "0s", "0x07", "10"] {
            assert!(lex(written).findings.is_empty(), "{written}");
        }
    }

    #[test]
    fn a_token_knows_whether_it_begins_its_line() {
        let lexed = lex("a\n  + b\n- c # said\n# alone\nand d");
        let firsts: Vec<bool> = lexed.tokens.iter().map(|token| token.first).collect();
        // a, +, b, -, c, and, d, the end: `+` and `and` go on with the line above.
        assert_eq!(
            firsts,
            [true, false, false, true, false, false, false, true]
        );
        assert_eq!(lexed.comments.len(), 1);
        assert_eq!(lexed.comments[0].line, 4);
        assert_eq!(
            lexed.comments[0]
                .span
                .of("a\n  + b\n- c # said\n# alone\nand d"),
            " alone"
        );
    }

    #[test]
    fn a_carriage_return_ends_a_line_only_with_its_line_feed() {
        let alone = "a carriage return without a line feed ends no line";
        // Before a line feed it is a part of the end of the line.
        assert_eq!(
            messages("let a = 1\r\n# said\r\nlet p = re\"a\"\r\nlet b = 2\r\n"),
            [""; 0]
        );
        // Inside a text in quotes it is a character of the text.
        assert_eq!(messages("let a = \"x\ry\"\nlet b = 'x\ry'\n"), [""; 0]);
        // Alone, an editor shows a line where the language has none: behind a comment
        // that would be a line of steps that no reader takes. It is told of where it
        // stands, with the line feed as its fix, and the text is read as the fix has
        // it: the tokens, their lines and the comments are those of the fixed text.
        for (text, at) in [
            ("# said\rlet b = 2\n", &[6][..]),
            ("let a = 1\rlet b = 2\n", &[9]),
            ("let a = 1 # said\r", &[16]),
            ("let a = 1\r", &[9]),
            ("let a = f\"{b\r}\"\n", &[12]),
            ("let a = [1,\r2]\r\n", &[11]),
            ("# a\r# b\r\n\r\rlet c = 1\n", &[3, 9, 10]),
            // What the fuzzer found: two lines in an editor, one comment for the reader.
            ("\r#!/usr/bin/\r#!/u|sr/bin/env -S env -S co", &[0, 12]),
        ] {
            let lexed = lex(text);
            assert!(lexed.whole, "{text:?}");
            let found: Vec<_> = lexed
                .findings
                .iter()
                .map(|found| (found.span, found.message.as_str(), found.fix.as_deref()))
                .collect();
            let wanted: Vec<_> = at
                .iter()
                .map(|&at| (Span::new(at, at + 1), alone, Some("\n")))
                .collect();
            assert_eq!(found, wanted, "{text:?}");
            let mut fixed = text.as_bytes().to_vec();
            for &at in at {
                fixed[at] = b'\n';
            }
            let fixed = lex(std::str::from_utf8(&fixed).unwrap());
            assert!(fixed.findings.is_empty(), "{text:?}");
            let tokens = |lexed: &Lexed| -> Vec<_> {
                let tokens = lexed.tokens.iter();
                tokens
                    .map(|token| (token.kind, token.span, token.line, token.first))
                    .collect()
            };
            assert_eq!(tokens(&lexed), tokens(&fixed), "{text:?}");
            let comments = |lexed: &Lexed| -> Vec<_> {
                let comments = lexed.comments.iter();
                comments
                    .map(|comment| (comment.line, comment.span))
                    .collect()
            };
            assert_eq!(comments(&lexed), comments(&fixed), "{text:?}");
        }
        // A pattern ends on its line, and so before a carriage return that is alone.
        let closed = "a pattern is not closed on its line";
        assert_eq!(messages("let p = re\"a\rb\"\n")[..2], [closed, alone]);
        assert_eq!(messages("let p = re\"a\\\rb\"\n")[..2], [closed, alone]);
        assert_eq!(
            messages("let p = re\"a\nb\"\n")[0],
            messages("let p = re\"a\rb\"\n")[0]
        );
    }

    #[test]
    fn texts_are_read() {
        let lexed = lex(r#""a\"b\\\n\t\u{1F600}" 'c:\n' re"\"hi\"" re'a\'b'"#);
        assert!(lexed.findings.is_empty(), "{:?}", lexed.findings);
        assert_eq!(
            lexed.texts,
            ["a\"b\\\n\t\u{1F600}", "c:\\n", "\\\"hi\\\"", "a\\'b"]
        );
        assert_eq!(
            lexed
                .tokens
                .iter()
                .map(|token| token.kind)
                .collect::<Vec<_>>(),
            [
                Kind::Text(0),
                Kind::Text(1),
                Kind::Pattern(2),
                Kind::Pattern(3),
                Kind::End
            ]
        );
    }

    #[test]
    fn a_text_with_values_is_its_pieces() {
        use Kind::*;
        let lexed = lex(r#"f"{len(job)} of {{job}} in {join(xs, ", ")}""#);
        assert!(lexed.findings.is_empty(), "{:?}", lexed.findings);
        assert_eq!(lexed.texts, [" of {job} in ", ", "]);
        assert_eq!(
            lexed
                .tokens
                .iter()
                .map(|token| token.kind)
                .collect::<Vec<_>>(),
            [
                TextOpen,
                ValueOpen(false),
                Word,
                Mark(super::Mark::RoundOpen),
                Word,
                Mark(super::Mark::RoundClose),
                ValueClose,
                TextPiece(0),
                ValueOpen(false),
                Word,
                Mark(super::Mark::RoundOpen),
                Word,
                Mark(super::Mark::Comma),
                Text(1),
                Mark(super::Mark::RoundClose),
                ValueClose,
                TextClose,
                End
            ]
        );
    }

    #[test]
    fn a_record_inside_a_text_with_values_keeps_its_braces() {
        use Kind::*;
        assert_eq!(
            kinds(r#"f"{ {a: 1}.a }""#),
            [
                TextOpen,
                ValueOpen(false),
                Mark(super::Mark::CurlyOpen),
                Word,
                Mark(super::Mark::Colon),
                Int,
                Mark(super::Mark::CurlyClose),
                Mark(super::Mark::Dot),
                Word,
                ValueClose,
                TextClose,
                End
            ]
        );
    }

    #[test]
    fn what_is_not_of_the_language_is_told() {
        assert_eq!(
            messages("10min"),
            ["`min` directly after a number is no unit of a duration"]
        );
        assert_eq!(
            messages(r#""a\eb""#),
            ["`\\e` is no escape of a text in double quotes"]
        );
        assert_eq!(lex(r#""a\eb""#).findings[0].fix.as_deref(), Some("\\u{1b}"));
        assert_eq!(lex(r#""a\eb""#).texts, ["aeb"]);
        assert_eq!(lex(r#""a\r\nb""#).texts, ["a\r\nb"]);
        assert_eq!(lex(r#"f"a\r{b}""#).texts, ["a\r"]);
        assert_eq!(messages("'open"), ["a text in single quotes is not closed"]);
        assert_eq!(
            messages("\"open\nlet a = 1"),
            ["a text in double quotes is not closed"]
        );
        assert_eq!(messages("a ? b"), ["`?` is no mark of the language"]);
        assert_eq!(
            messages("a\u{a0}b"),
            ["the space U+00A0 is not the plain one"]
        );
        assert_eq!(
            messages(r#"f"a } b""#),
            ["a single `}` in a text with values"]
        );
        assert_eq!(messages(r#"f"a {b""#).len(), 1);
        assert_eq!(
            messages(r#""\u{110000}""#),
            ["this is no character of Unicode"]
        );
    }

    #[test]
    fn a_text_of_nothing_but_escapes_in_single_quotes_is_warned_of() {
        let lexed = lex(r"join(job, '\n') + '\d+' + 'C:\new'");
        assert_eq!(lexed.findings.len(), 1);
        assert_eq!(lexed.findings[0].code, Code::RawEscape);
        assert_eq!(lexed.findings[0].span.of(r"join(job, '\n')"), r"'\n'");
        assert_eq!(lex(r"'\r\n'").findings[0].code, Code::RawEscape);
    }

    /// A text in the braces of another is written as anywhere else. What other languages
    /// want there is told of once, where it begins, and read as its fix has it.
    #[test]
    fn a_quote_in_the_braces_of_a_text_has_no_backslash() {
        let message = "a quote in the braces of a text has no backslash before it";
        for (written, meant) in [
            (r#"f"{join(a, \", \")}"; b"#, r#"f"{join(a, ", ")}"; b"#),
            (r#"f"{join(a, \', \')}"; b"#, r#"f"{join(a, ', ')}"; b"#),
            // Only the first of the two has one.
            (r#"f"{join(a, \", ")}"; b"#, r#"f"{join(a, ", ")}"; b"#),
            // Its end is that quote, and not the next one that has a backslash.
            (
                r#"f"{join(a, \", ")} {g(\"\")}"; b"#,
                r#"f"{join(a, ", ")} {g("")}"; b"#,
            ),
            // What stands outside the braces, and inside a text in them, is as it was.
            (
                r#"f"\"{f(\"a\n\", "\"", \"}\")}\" {g(\"b\\\")} \""; b"#,
                r#"f"\"{f("a\n", "\"", "}")}\" {g("b\\")} \""; b"#,
            ),
            // In the braces of a text that stands in braces.
            (
                r#"f"{f"{join(a, \", \")}"}{g(\"\")}"; b"#,
                r#"f"{f"{join(a, ", ")}"}{g("")}"; b"#,
            ),
        ] {
            let (found, without) = (lex(written), lex(meant));
            assert!(without.findings.is_empty(), "{meant}");
            assert_eq!(found.findings.len(), 1, "{written}: {:?}", found.findings);
            let finding = &found.findings[0];
            assert_eq!(finding.message, message);
            // At the first that is taken away.
            let first = written.bytes().zip(meant.bytes()).position(|(a, b)| a != b);
            assert_eq!(Some(finding.span.start as usize), first, "{written}");
            assert_eq!(fixed(written, finding), meant);
            // Nothing else is read in another way.
            let kinds = |lexed: &Lexed| -> Vec<Kind> {
                lexed.tokens.iter().map(|token| token.kind).collect()
            };
            assert_eq!(kinds(&found), kinds(&without), "{written}");
            assert_eq!(found.texts, without.texts, "{written}");
            assert!(found.whole);
        }
        // Another text with values, whose letter goes with it.
        let nested = r#"f"{f\"{a}\"}""#;
        let found = lex(nested);
        assert_eq!(found.findings.len(), 1, "{:?}", found.findings);
        assert_eq!(fixed(nested, &found.findings[0]), r#"f"{f"{a}"}""#);
        assert!(!found.tokens.iter().any(|token| token.kind == Kind::Word));
        // A quote that no other ends leaves the text open, and the hint says how it is written.
        let open = lex("f\"{a \\\"}\"\nlet b = 2");
        assert_eq!(open.findings.len(), 1, "{:?}", open.findings);
        assert_eq!(open.findings[0].message, "a text with values is not closed");
        assert_eq!(open.findings[0].hint.as_deref(), Some(OF_SLASHES));
        // Another text behind it has none, and is not told of.
        let behind = lex("f\"{a \\\"}\"\nlet b = f\"{c}\"");
        assert_eq!(behind.findings.len(), 1, "{:?}", behind.findings);
        // What stands behind it is read as it is, and not as a part of the text.
        let two = "action a() {\n  out.print f\"{join(x, \\\", \\\")}\"\n}\naction b() {\n  out.print \"passed\"\n}\n";
        assert_eq!(messages(two), [message]);
        // Outside a text with values a backslash is no mark, as before.
        let lone = messages(r#"join(a, \", \")"#);
        assert_eq!(
            lone[0],
            "a backslash stands only inside a text or a pattern"
        );
    }

    /// The text as the fix of a finding makes it.
    fn fixed(source: &str, finding: &Found) -> String {
        let (start, end) = (finding.span.start as usize, finding.span.end as usize);
        let fix = finding.fix.as_deref().expect("a fix");
        format!("{}{fix}{}", &source[..start], &source[end..])
    }

    #[test]
    fn an_open_text_ends_with_its_line() {
        let lexed = lex("let a = \"open\nlet b = 2\n");
        // let a = "", let b = 2, the end.
        assert_eq!(lexed.tokens.len(), 9);
        assert!(lexed.tokens[4].first);
    }

    #[test]
    fn a_word_is_what_a_name_is_written_as() {
        // The tokens of the text are that word and the end.
        let is_lexed = |text: &str| {
            let lexed = lex(text);
            let kinds: Vec<Kind> = lexed.tokens.iter().map(|token| token.kind).collect();
            let is_whole = |word: &Token| word.span.of(text) == text;
            lexed.findings.is_empty()
                && kinds == [Kind::Word, Kind::End]
                && lexed.tokens.first().is_some_and(is_whole)
        };
        for word in ["a", "_a", "a_1", "Abc", "if", "f", "re"] {
            assert!(is_word(word) && is_lexed(word), "{word}");
        }
        for other in [
            "", "1a", "a b", "a.b", "a-b", " a", "a ", "a\n", "é", "f\"x\"", "a#",
        ] {
            assert!(!is_word(other) && !is_lexed(other), "{other:?}");
        }
    }
}

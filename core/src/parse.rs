//! The second part of the reader: tokens become the tree, by going down the grammar of
//! RFC 0017, "The language: its text".
//!
//! Every finding of the text is made on the way. After an error the reader goes on at
//! the next line or at the end of the block, so that one reading gives the findings of
//! the whole file. Where the text holds a mark or a word that another language has for
//! something this one has, the finding carries the fix, and the reader goes on as if the
//! fix had been made.

mod items;
mod matches;
mod reserved;
mod steps;
#[cfg(test)]
mod tests;
mod types;
mod values;

pub(crate) use values::computed_key;

use crate::finding::{Found, Kept};
use crate::span::Span;
use crate::tables::HashSet;
use crate::token::{self, Comment, Kind, Mark, Token};
use crate::tree::{File, Name, Word, Words};

use reserved::Met;

/// A file as it was read, and what was found in it.
#[derive(Debug)]
pub(crate) struct Parsed {
    pub(crate) file: File,
    pub(crate) findings: Vec<Found>,
    /// Whether the tree holds all of the text: nothing was given up, and what was wrong
    /// was read as its fix has it. Names are looked for only in such a tree, since a
    /// `let` that was given up would make every use of its name a finding.
    pub(crate) whole: bool,
}

/// The words that are never names.
pub(crate) const NEVER: [&str; 20] = [
    "and", "or", "not", "in", "if", "then", "else", "for", "where", "let", "as", "when", "gives",
    "starts", "ends", "matches", "true", "false", "none", "retry",
];

/// How deep values, steps and brackets may stand inside one another.
const DEPTH: u32 = 64;

/// A record in what an example is given.
#[derive(Clone, Copy, PartialEq)]
enum InGiven {
    /// That record itself. Its own keys may be calls.
    Names,
    /// One in it, whose keys may be further words of a name.
    Words,
}

/// A finding was made, and what was being read is given up.
#[derive(Debug)]
struct Stop;

type Read<T> = Result<T, Stop>;

/// Reads a file. A file over `limit` bytes is not read.
pub(crate) fn parse(source: &str, limit: usize) -> Parsed {
    if source.len() > limit {
        let found = Found::syntax(
            Span::default(),
            format!("the file is over the limit of {limit} bytes"),
        );
        return Parsed {
            file: File { items: Vec::new() },
            findings: vec![found],
            whole: false,
        };
    }
    let lexed = token::lex(source);
    let mut parser = Parser {
        source,
        tokens: lexed.tokens,
        texts: lexed.texts,
        comments: lexed.comments,
        at: 0,
        open: 0,
        depth: 0,
        findings: Kept::of(lexed.findings),
        in_function: false,
        in_defer: false,
        loops: 0,
        when_open: None,
        given_at: None,
        gave_up: false,
        met: Vec::new(),
        declared: HashSet::default(),
        types: Vec::new(),
    };
    let file = parser.file();
    parser.unknown_types();
    if parser.met.iter().any(|met| met.names) {
        reserved::told(source, &parser.tokens, &parser.met, &mut parser.findings);
    }
    let whole = lexed.whole && !parser.gave_up;
    Parsed {
        file,
        findings: parser.findings.in_order(),
        whole,
    }
}

struct Parser<'a> {
    source: &'a str,
    tokens: Vec<Token>,
    texts: Vec<String>,
    comments: Vec<Comment>,
    at: usize,
    /// How many brackets are open: inside them the end of a line means nothing.
    open: u32,
    depth: u32,
    findings: Kept,
    /// Whether the steps that are read are those of a function, which only computes.
    in_function: bool,
    in_defer: bool,
    /// How many loops are open around the step that is read, inside its `defer` if it
    /// stands in one.
    loops: u32,
    /// While the `when` of a rule is read, how many brackets were open where it began:
    /// at that depth a `=>` after a word is the rule's, and the word is its condition.
    when_open: Option<u32>,
    /// Where a record of what an example is given begins, while that is read, and which one
    /// of them it is.
    given_at: Option<(usize, InGiven)>,
    /// Whether something that was being read was given up, so that the tree lacks it.
    gave_up: bool,
    /// The words that are never names, where a name or a value was wanted.
    met: Vec<Met>,
    /// The names of the records that the file declares, and the words that stand for a type
    /// and are none of the language: each of those is to be one of these.
    declared: HashSet<Box<str>>,
    types: Vec<Word>,
}

impl<'a> Parser<'a> {
    fn ahead(&self, by: usize) -> Token {
        self.tokens[(self.at + by).min(self.tokens.len() - 1)]
    }

    fn peek(&self) -> Token {
        self.ahead(0)
    }

    /// The span of the token that was taken last.
    fn last(&self) -> Span {
        self.tokens[self.at.saturating_sub(1)].span
    }

    fn bump(&mut self) -> Token {
        let token = self.peek();
        if self.at < self.tokens.len() - 1 {
            self.at += 1;
        }
        token
    }

    fn text_of(&self, token: Token) -> &'a str {
        token.span.of(self.source)
    }

    /// The word that stands `by` tokens ahead, if a word stands there.
    fn word_ahead(&self, by: usize) -> Option<&'a str> {
        let token = self.ahead(by);
        (token.kind == Kind::Word).then(|| self.text_of(token))
    }

    fn is_word(&self, by: usize, word: &str) -> bool {
        self.word_ahead(by) == Some(word)
    }

    #[inline]
    fn is_mark(&self, by: usize, mark: Mark) -> bool {
        self.ahead(by).kind == Kind::Mark(mark)
    }

    /// Whether the next token goes on with what is being read: it stands on the same
    /// line, or inside brackets.
    fn here(&self) -> bool {
        self.open > 0 || !self.peek().first
    }

    /// Whether an argument of a call begins here, with its name: a name and `=` on the
    /// line of the name. A step is complete at the end of a line that ends with a name,
    /// so a `=` on the next line is no part of it. The arguments of a function stand in
    /// brackets, where the end of a line means nothing, and are not asked here.
    fn argument_ahead(&self) -> bool {
        self.peek().kind == Kind::Word && self.is_mark(1, Mark::Is) && !self.ahead(1).first
    }

    /// Whether what is being read ends here: at the end of its line, at `;`, at the `}`
    /// of its block or at the end of the file.
    fn at_end(&self) -> bool {
        let token = self.peek();
        (self.open == 0 && token.first)
            || matches!(
                token.kind,
                Kind::End | Kind::Mark(Mark::Semicolon | Mark::CurlyClose)
            )
    }

    /// Whether a bracket closes after a comma that was taken. Where it closes on the
    /// line of the comma, the comma is taken away: it has a use where each of what the
    /// bracket holds has a line of its own, so that a line put in after the last one
    /// changes no other.
    fn closes_after(&mut self, comma: Token, close: Mark, what: &str) -> bool {
        if !self.is_mark(0, close) {
            return false;
        }
        let between = Span {
            start: comma.span.end,
            end: self.peek().span.start,
        };
        if !between.of(self.source).contains('\n') {
            let message = format!("a comma with no {what} after it");
            self.found(Found::syntax(comma.span, message).fix(""));
        }
        true
    }

    /// Whether the two tokens ahead stand directly beside one another.
    fn joined(&self, by: usize) -> bool {
        self.ahead(by).span.end == self.ahead(by + 1).span.start
    }

    fn found(&mut self, found: Found) {
        self.findings.keep(found);
    }

    fn stop<T>(&mut self, found: Found) -> Read<T> {
        self.found(found);
        self.gave_up = true;
        Err(Stop)
    }

    /// How a token is named in a message.
    fn shown(&self, token: Token) -> String {
        match token.kind {
            Kind::End => "the end of the file".to_owned(),
            Kind::Text(_) | Kind::TextOpen | Kind::TextPiece(_) | Kind::TextClose => {
                "a text".to_owned()
            }
            Kind::Bytes(_) => "bytes".to_owned(),
            Kind::Pattern(_) => "a pattern".to_owned(),
            Kind::ValueOpen(_) | Kind::ValueClose => "a brace of a text with values".to_owned(),
            _ => format!("`{}`", self.text_of(token)),
        }
    }

    /// The finding that something else stands where `what` was expected.
    fn expected<T>(&mut self, what: &str) -> Read<T> {
        let token = self.peek();
        let message = format!("{} where {what} was expected", self.shown(token));
        let found = Found::syntax(token.span, message);
        // A mark that is written twice is an operator of another language.
        let before = self.tokens[self.at.saturating_sub(1)];
        let twice = before.kind == token.kind && before.span.end == token.span.start;
        self.stop(match token.kind {
            Kind::Mark(Mark::Less) if twice => {
                found.hint("`bit.left(x, 2)` moves the bits of a number")
            }
            Kind::Mark(Mark::Greater) if twice => {
                found.hint("`bit.right(x, 2)` moves the bits of a number")
            }
            Kind::Mark(Mark::Star) if twice => found.hint("`pow(x, 2)` is a power"),
            _ => found,
        })
    }

    fn mark(&mut self, mark: Mark, what: &str) -> Read<Token> {
        if self.is_mark(0, mark) {
            Ok(self.bump())
        } else {
            self.expected(what)
        }
    }

    /// A word of the language that the grammar puts at this place.
    fn keyword(&mut self, word: &str) -> Read<Token> {
        if self.is_word(0, word) {
            Ok(self.bump())
        } else {
            self.expected(&format!("`{word}`"))
        }
    }

    /// A word that is written as a name.
    fn word(&mut self, what: &str) -> Read<Word> {
        let token = self.peek();
        let Some(text) = self.word_ahead(0) else {
            return self.expected(what);
        };
        if NEVER.contains(&text) {
            // What is given a new value and what an argument is called have their name
            // from elsewhere.
            let names = !matches!(
                what,
                "the name that is given a new value" | "the name of an argument"
            );
            self.met.push(Met {
                span: token.span,
                names,
            });
            let message = format!("`{text}` is a word of the language, and cannot be {what}");
            return self.stop(Found::syntax(token.span, message));
        }
        self.bump();
        Ok(Word {
            text: text.into(),
            span: token.span,
        })
    }

    /// The word after the dot that was taken last, which is a name whatever it is.
    ///
    /// It stands on the line of its dot. The end of a line means nothing inside
    /// brackets, and a value goes on over it after an operator, a comma or a word that
    /// needs something after it (RFC 0017, "Lines"): a dot is none of these. So a word
    /// on the next line is what it is at the head of any line, and the name above it
    /// is half written.
    fn word_after_dot(&mut self) -> Read<Word> {
        let dot = self.tokens[self.at.saturating_sub(1)];
        let token = self.peek();
        if self.open == 0 && token.kind != Kind::End && token.line != dot.line {
            return self.stop(
                Found::syntax(
                    dot.span,
                    "the end of the line where a name after the dot was expected",
                )
                .hint("the word after a dot stands on the line of its dot, or inside brackets"),
            );
        }
        match self.word_ahead(0) {
            Some(text) => {
                self.bump();
                Ok(Word {
                    text: text.into(),
                    span: token.span,
                })
            }
            None => self.expected("a name after the dot"),
        }
    }

    /// A name with its dots.
    fn name(&mut self, what: &str) -> Read<Name> {
        let word = self.word(what)?;
        if !(self.is_mark(0, Mark::Dot) && self.here()) {
            let words = Words::One(word);
            return Ok(Name { words });
        }
        let mut words = Vec::with_capacity(2);
        words.push(word);
        while self.is_mark(0, Mark::Dot) && self.here() {
            self.bump();
            words.push(self.word_after_dot()?);
        }
        let words = Words::Many(words.into_boxed_slice());
        Ok(Name { words })
    }

    /// Goes one deeper into values, steps and brackets, up to the limit.
    fn enter(&mut self) -> Read<()> {
        if self.depth >= DEPTH {
            let span = self.peek().span;
            return self.stop(Found::syntax(
                span,
                "values, steps and brackets stand more than 64 deep inside one another",
            ));
        }
        self.depth += 1;
        Ok(())
    }

    /// After an error: goes on at the next line, or at the end of the block that is
    /// being read. `from` is where the step or the item began, so that something is
    /// always passed over.
    fn skip(&mut self, from: usize) {
        if self.at == from && self.peek().kind != Kind::End {
            self.at += 1;
        }
        // The brackets that what was given up had opened are still open.
        let mut open = Open::default();
        for token in &self.tokens[from..self.at] {
            open.count(token.kind);
        }
        loop {
            let token = self.peek();
            let outside = open.curly == 0 && open.other == 0;
            match token.kind {
                Kind::End => return,
                _ if token.first && outside => return,
                Kind::Mark(Mark::CurlyClose) if open.curly == 0 => return,
                Kind::Mark(Mark::Semicolon) if outside => {
                    self.at += 1;
                    return;
                }
                kind => open.count(kind),
            }
            self.at += 1;
        }
    }

    /// The comment lines directly above a line, the first of them first.
    fn comment_above(&self, line: u32) -> Vec<Span> {
        let end = self.comments.partition_point(|comment| comment.line < line);
        let mut start = end;
        let mut wanted = line;
        while start > 0 && wanted > 1 && self.comments[start - 1].line == wanted - 1 {
            start -= 1;
            wanted -= 1;
        }
        // A first line `#!…` says what runs the file, and is no part of a description.
        self.comments[start..end]
            .iter()
            .filter(|comment| !(comment.line == 1 && comment.span.of(self.source).starts_with('!')))
            .map(|comment| comment.span)
            .collect()
    }
}

/// The brackets that are open at a place in the tokens.
#[derive(Default)]
struct Open {
    curly: u32,
    /// Round and square ones.
    other: u32,
}

impl Open {
    fn count(&mut self, kind: Kind) {
        match kind {
            Kind::Mark(Mark::CurlyOpen) => self.curly += 1,
            Kind::Mark(Mark::CurlyClose) => self.curly = self.curly.saturating_sub(1),
            Kind::Mark(Mark::RoundOpen | Mark::SquareOpen) => self.other += 1,
            Kind::Mark(Mark::RoundClose | Mark::SquareClose) => {
                self.other = self.other.saturating_sub(1)
            }
            _ => {}
        }
    }
}

/// A word of another language at the head of a step or of an item, and what this
/// language has for it.
pub(crate) fn other_language(word: &str) -> Option<&'static str> {
    Some(match word {
        "try" => {
            "there is no `try`: `else { }` after the step that may fail, and `defer` for what must be done on every way out"
        }
        "catch" | "except" | "rescue" => {
            "there is nothing to catch: `else { }` stands after the step that may fail, with the failure under the name `failed`"
        }
        "finally" | "ensure" => {
            "there is no `finally`: `defer { }` stands beside the step that it undoes"
        }
        "raise" | "throw" => {
            "a failure is made with `fail`: `fail \"MESSAGE\"`, or `fail failed` to pass one on"
        }
        "elif" | "elsif" | "elseif" => "it is written `else if`",
        "def" | "function" | "func" => {
            "a function is `fn NAME(…) = VALUE` or `fn NAME(…) { }`, and steps stand in `action NAME(…) { }`"
        }
        "lambda" => {
            "a function is written where it is given, as `NAME => VALUE`, and only to a function of the language that takes one"
        }
        "class" | "struct" | "interface" | "type" => {
            "a file declares the fields of a record with `record NAME { FIELD: TYPE, … }`"
        }
        "import" | "require" | "include" | "source" => {
            "another file is taken with `use \"FILE.cotl\" as NAME`, at the head of the file"
        }
        "var" | "const" | "local" => {
            "a name is given with `let`, changed with `set`, and kept between runs with `keep`"
        }
        "exit" => "`stop` ends a run as done, and `fail` ends it as failed",
        "pass" => "`pass` stands only after `else`",
        "until" => "`wait until VALUE up to DURATION` waits, and a `for` with `break` ends early",
        "do" | "done" | "then" | "fi" | "end" | "begin" => "a block stands in `{` and `}`",
        "switch" | "case" => {
            "a choice among several is `match VALUE { … }`, with a part for each, or `if … { } else if … { } else { }`"
        }
        "match" => {
            "`match` stands before a name or a value that is written, and then `{`: `let` gives any other value a name"
        }
        "echo" | "print" | "println" | "printf" | "puts" => {
            "writing is an action of the host: its page names it"
        }
        "with" => "there is no `with`: `defer { }` does what must be done at the end",
        "foreach" => "it is written `for NAME in LIST { }`",
        "loop" | "repeat" => {
            "a loop is `for NAME in LIST { }`, and `while VALUE { }` at a place for scripts"
        }
        _ => return None,
    })
}

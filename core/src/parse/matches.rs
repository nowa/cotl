//! `match`: one value, and the first of several parts that it fits.
//!
//! The word is the language's only where a name or a value that is written stands directly
//! behind it, and a `{` behind that value. No other text has two values beside one another
//! and a brace after them, so a function, an action or a name that is called `match` stays
//! what it is.

use super::{NEVER, Parser, Read, Stop};
use crate::finding::Found;
use crate::span::Span;
use crate::token::{Kind, Mark, Token};
use crate::tree::{Block, Case, Cases, Else, Match, MatchPart, StepKind, Value, ValueKind};

/// The words that stand between two values, and those that may stand before one.
const BETWEEN: [&str; 7] = ["and", "or", "in", "starts", "ends", "matches", "not"];

impl Parser<'_> {
    /// Whether a `match` of the language begins at the word `match` that is next. It is asked
    /// of no other word: each name and each step of a file would take the time of it.
    #[cold]
    #[inline(never)]
    pub(super) fn is_match(&self) -> bool {
        let first = self.ahead(1);
        let on_line = |token: Token| self.open > 0 || !token.first;
        let begins = match first.kind {
            Kind::Word => !NEVER.contains(&self.text_of(first)) || self.is_written_word(first),
            Kind::Int
            | Kind::Num
            | Kind::Duration
            | Kind::Text(_)
            | Kind::TextOpen
            | Kind::Bytes(_) => true,
            _ => false,
        };
        if !begins || !on_line(first) {
            return false;
        }
        // Goes to the end of the value: to a brace behind one that is complete.
        let (mut open, mut complete) = (0_u32, false);
        for by in 1.. {
            let token = self.ahead(by);
            match token.kind {
                Kind::End => return false,
                Kind::Mark(Mark::CurlyOpen) if open == 0 && complete => {
                    return on_line(token) && !(by == 2 && self.is_of_example(first));
                }
                Kind::Mark(Mark::CurlyOpen | Mark::RoundOpen | Mark::SquareOpen)
                | Kind::ValueOpen(_) => open += 1,
                Kind::TextOpen if open > 0 || !complete => open += 1,
                Kind::Mark(Mark::CurlyClose | Mark::RoundClose | Mark::SquareClose)
                | Kind::ValueClose
                | Kind::TextClose => {
                    if open == 0 {
                        return false;
                    }
                    open -= 1;
                    complete = true;
                }
                _ if open > 0 => {}
                Kind::Word if BETWEEN.contains(&self.text_of(token)) => complete = false,
                Kind::Mark(
                    Mark::Comma
                    | Mark::Semicolon
                    | Mark::Colon
                    | Mark::Is
                    | Mark::Add
                    | Mark::Arrow,
                ) => return false,
                Kind::Mark(_) => complete = false,
                // Two values beside one another.
                _ if complete => return false,
                _ => complete = true,
            }
        }
        false
    }

    /// Whether the word behind a name `match` is one that has a record behind it in an `example`:
    /// `example match keeps {n: 1}`. A record begins with a field, and the parts of a `match`
    /// with what they fit.
    fn is_of_example(&self, word: Token) -> bool {
        matches!(self.text_of(word), "given" | "fails" | "keeps")
            && match self.ahead(3).kind {
                Kind::Mark(Mark::CurlyClose | Mark::RoundOpen) => true,
                Kind::Word | Kind::Text(_) => self.ahead(4).kind == Kind::Mark(Mark::Colon),
                _ => false,
            }
    }

    /// What to say of a `{` behind `match (c)`, which other languages have, and which is a use
    /// of a name of the file here.
    pub(super) fn match_before(&self) -> Option<&'static str> {
        if !self.is_mark(0, Mark::CurlyOpen) {
            return None;
        }
        let mut open = 0_u32;
        for at in (0..self.at).rev() {
            match self.tokens[at].kind {
                Kind::Mark(Mark::RoundClose) => open += 1,
                Kind::Mark(Mark::RoundOpen) if open == 1 => {
                    let word = self.tokens[at.checked_sub(1)?];
                    let is_it = word.kind == Kind::Word && self.text_of(word) == "match";
                    return is_it.then_some(
                        "`match` has no brackets around its value: `match c { … }`, and `let` gives a name to one that needs them",
                    );
                }
                Kind::Mark(Mark::RoundOpen) => open -= 1,
                _ if open == 0 => return None,
                _ => {}
            }
        }
        None
    }

    fn is_written_word(&self, token: Token) -> bool {
        matches!(self.text_of(token), "true" | "false" | "none")
    }

    /// `"match" value "{" { arms "=>" value end } "}"`
    pub(super) fn match_value(&mut self) -> Read<Value> {
        let start = self.peek().span;
        let of = self.parts(Self::part_of_value)?;
        Ok(Value {
            span: start.to(self.last()),
            kind: ValueKind::Match(Box::new(of)),
        })
    }

    /// `"match" value "{" { arms ( block | "pass" ) end } "}"`
    pub(super) fn match_step(&mut self) -> Read<StepKind> {
        let of = self.parts(Self::part_of_steps)?;
        Ok(StepKind::Match(Box::new(of)))
    }

    /// The value and the parts. The end of a line ends a part, wherever the `match` stands.
    fn parts<T>(&mut self, then: fn(&mut Self) -> Read<T>) -> Read<Match<T>> {
        self.bump();
        let of = self.value()?;
        let open = self.mark(Mark::CurlyOpen, "`{`")?;
        self.enter()?;
        let outside = std::mem::replace(&mut self.open, 0);
        let when = self.when_open.take();
        let mut parts: Vec<MatchPart<T>> = Vec::new();
        let closed = loop {
            match self.peek().kind {
                Kind::Mark(Mark::CurlyClose) => break true,
                Kind::End => break false,
                Kind::Mark(Mark::Semicolon) => {
                    self.bump();
                    continue;
                }
                _ => {}
            }
            let from = self.at;
            match self.part(then) {
                Ok(part) => {
                    if let Some(MatchPart {
                        cases: Cases::Else(span),
                        ..
                    }) = parts.last()
                    {
                        let message =
                            "`else` is the last part: it fits whatever no part before it does";
                        self.found(Found::syntax(*span, message));
                    }
                    parts.push(part);
                    self.end_of_part(from);
                }
                Err(Stop) => self.skip(from),
            }
        };
        (self.open, self.when_open) = (outside, when);
        self.depth -= 1;
        if !closed {
            return self.stop(Found::syntax(open.span, "this `{` is not closed"));
        }
        let close = self.bump();
        Ok(Match {
            of,
            braces: open.span.to(close.span),
            parts,
        })
    }

    fn end_of_part(&mut self, from: usize) {
        if self.is_mark(0, Mark::Comma) {
            let comma = self.bump();
            let fix = if self.at_end() { "" } else { ";" };
            let message = "a part of a `match` ends with its line, or at `;`";
            self.found(Found::syntax(comma.span, message).fix(fix));
        } else if !self.at_end() {
            let token = self.peek();
            let message = format!("{} after the end of a part", self.shown(token));
            self.found(
                Found::syntax(token.span, message).hint("a part ends with its line, or at `;`"),
            );
            self.skip(from);
        }
    }

    fn part<T>(&mut self, then: fn(&mut Self) -> Read<T>) -> Read<MatchPart<T>> {
        let start = self.peek().span;
        let cases = self.cases()?;
        let head = start.to(self.last());
        if let Some(word @ ("if" | "where" | "when" | "and")) = self.word_ahead(0) {
            let message = format!("`{word}` after what a part fits: a part has no condition");
            let found = Found::syntax(self.peek().span, message)
                .hint("an `if` stands inside the part, or in the place of the `match`");
            return self.stop(found);
        }
        Ok(MatchPart {
            cases,
            head,
            then: then(self)?,
        })
    }

    /// `arms = "else" | name { "|" name } | written { "|" written }`
    fn cases(&mut self) -> Read<Cases> {
        let token = self.peek();
        if self.is_word(0, "case") && self.begins_a_case(1) {
            self.bump();
            let span = Span {
                start: token.span.start,
                end: self.peek().span.start,
            };
            let message = "a part begins with what it fits, and has no `case` before it";
            self.found(Found::syntax(span, message).fix(""));
        }
        let token = self.peek();
        match self.word_ahead(0) {
            Some("else") => return Ok(Cases::Else(self.bump().span)),
            Some(word @ ("_" | "default")) if !self.declared.contains(word) => {
                self.bump();
                let message = format!("`{word}` is `else` here");
                self.found(Found::syntax(token.span, message).fix("else"));
                return Ok(Cases::Else(token.span));
            }
            _ => {}
        }
        let mut all = vec![self.case()?];
        loop {
            let token = self.peek();
            let shown = match token.kind {
                Kind::Mark(Mark::Bar) => None,
                Kind::Mark(Mark::OrOr) => Some("||"),
                Kind::Mark(Mark::Comma) => Some(","),
                Kind::Word if self.is_word(0, "or") => Some("or"),
                _ => return Ok(Cases::These(all)),
            };
            let mut span = self.bump().span;
            if let Some(shown) = shown {
                // A row of bars is one `|` as well: with the first two alone replaced, the bar
                // that stands there and the next would be `||` again.
                while shown == "||"
                    && matches!(self.peek().kind, Kind::Mark(Mark::OrOr | Mark::Bar))
                {
                    span.end = self.bump().span.end;
                }
                let fix = if shown == "," { " |" } else { "|" };
                let message = format!("`{shown}` between what a part fits is `|`");
                self.found(Found::syntax(span, message).fix(fix));
            }
            all.push(self.case()?);
        }
    }

    fn begins_a_case(&self, by: usize) -> bool {
        let token = self.ahead(by);
        match token.kind {
            Kind::Word => !NEVER.contains(&self.text_of(token)) || self.is_written_word(token),
            Kind::Int | Kind::Num | Kind::Duration | Kind::Text(_) | Kind::Bytes(_) => true,
            Kind::Mark(Mark::Minus) => true,
            _ => false,
        }
    }

    fn case(&mut self) -> Read<Case> {
        let token = self.peek();
        if !self.begins_a_case(0) {
            return self.no_case(token);
        }
        if token.kind != Kind::Word || self.is_written_word(token) {
            return Ok(Case::Written(self.unary()?));
        }
        let name = self.name("the name of a record")?;
        if self.is_mark(0, Mark::RoundOpen) {
            let shown = name.text();
            let message = format!("`{shown}(` where a part names a record alone");
            let hint = format!(
                "in the part of `{shown}` the value has the fields of that record, and they are read from the value"
            );
            return self.stop(Found::syntax(name.span(), message).hint(hint));
        }
        Ok(Case::Record(name))
    }

    /// Something that no part fits: a list, a record, a text with values, a pattern.
    fn no_case(&mut self, token: Token) -> Read<Case> {
        let what = match token.kind {
            Kind::Mark(Mark::SquareOpen) => "a list",
            Kind::Mark(Mark::CurlyOpen) => "a record",
            Kind::TextOpen => "a text with values",
            Kind::Pattern(_) => "a pattern",
            Kind::Mark(Mark::RoundOpen) => "a value in brackets",
            _ => {
                return self.expected("the name of a record, a value that is written, or `else`");
            }
        };
        let message = format!(
            "{what} is nothing that a part fits: it has the name of a record, or a text, a number, a duration, bytes, `true`, `false` or `none`, as it is written"
        );
        let hint = if matches!(token.kind, Kind::Pattern(_)) {
            "`if VALUE matches re\"…\"` holds a text against a pattern"
        } else {
            "`if VALUE == …` holds the value against any other"
        };
        self.stop(Found::syntax(token.span, message).hint(hint))
    }

    /// What a part of a value has: `=> VALUE`.
    fn part_of_value(&mut self) -> Read<Value> {
        let token = self.peek();
        match token.kind {
            Kind::Mark(Mark::Arrow) => {
                self.bump();
            }
            Kind::Mark(Mark::Colon | Mark::Is) => {
                self.bump();
                let message = format!("{} where `=>` was expected", self.shown(token));
                self.found(Found::syntax(token.span, message).fix(" =>"));
            }
            Kind::Mark(Mark::CurlyOpen) => return self.braces_of_value(),
            _ => return self.expected("`=>`"),
        }
        self.value()
    }

    /// `added { c.path }` in a `match` that is a value.
    fn braces_of_value(&mut self) -> Read<Value> {
        let from = self.at;
        let (findings, gave_up) = (self.findings.len(), self.gave_up);
        let open = self.bump();
        self.open += 1;
        let value = self.value();
        self.open -= 1;
        let message = "a part of a `match` that is a value has `=> VALUE`, and no block";
        if let Ok(value) = value
            && self.is_mark(0, Mark::CurlyClose)
        {
            let span = open.span.to(self.bump().span);
            let fix = format!("=> {}", value.span.of(self.source));
            self.found(Found::syntax(span, message).fix(fix));
            return Ok(value);
        }
        self.findings.truncate(findings);
        (self.at, self.gave_up) = (from, gave_up);
        let hint = "steps stand in the parts of a `match` that is itself a step";
        self.stop(Found::syntax(open.span, message).hint(hint))
    }

    /// What a part among steps has: a block, or `pass`.
    fn part_of_steps(&mut self) -> Read<Else> {
        if self.is_word(0, "pass") {
            return Ok(Else::Pass(self.bump().span));
        }
        if !self.is_mark(0, Mark::Arrow) {
            return self.block().map(Else::Steps);
        }
        let arrow = self.bump();
        let message = "a part of a `match` among steps has a block, and no `=>`";
        if self.is_mark(0, Mark::CurlyOpen) || self.is_word(0, "pass") {
            let span = Span {
                start: arrow.span.start,
                end: self.peek().span.start,
            };
            self.found(Found::syntax(span, message).fix(""));
            return self.part_of_steps();
        }
        let step = self.step()?;
        let span = arrow.span.to(step.span);
        let fix = format!("{{ {} }}", step.span.of(self.source));
        self.found(Found::syntax(span, message).fix(fix));
        Ok(Else::Steps(Block {
            steps: vec![step],
            span,
        }))
    }
}

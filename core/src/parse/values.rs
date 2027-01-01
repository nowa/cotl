//! Values: what is computed and changes nothing.

use super::reserved::Met;
use super::types::computed;
use super::{InGiven, NEVER, Parser, Read};
use crate::elsewhere::here;
use crate::finding::{Code, Found};
use crate::span::Span;
use crate::token::{Kind, Mark, UNITS, plain, whole};
use crate::tree::{
    Argument, Body, Build, Compare, Field, Given, Key, Name, Operator, Place, Quantity, Search,
    TextPart, Value, ValueKind, Word, Words,
};
use crate::value::{Duration, Num};

/// The finding of a name of a field that is computed and has no round brackets.
pub(crate) fn computed_key(key: Span, source: &str) -> Found {
    Found::syntax(key, "a name that is computed stands in round brackets")
        .fix(format!("({})", key.of(source)))
}

impl Parser<'_> {
    /// `value = "if" value "then" value "else" value | "match" value "{" … "}" | or`
    pub(super) fn value(&mut self) -> Read<Value> {
        self.enter()?;
        let value = match self.word_ahead(0) {
            Some("if") => self.choice(),
            Some("match") if self.is_match() => self.match_value(),
            _ => self.or(),
        };
        self.depth -= 1;
        value
    }

    /// A value inside brackets, where the end of a line means nothing.
    fn value_inside(&mut self) -> Read<Value> {
        self.open += 1;
        let value = self.value();
        self.open -= 1;
        value
    }

    /// `if c then a else b`. A chain of them after `else` lies flat.
    fn choice(&mut self) -> Read<Value> {
        let start = self.peek().span;
        let mut arms = Vec::new();
        while self.is_word(0, "if") {
            self.bump();
            let test = self.value()?;
            if !self.is_word(0, "then") {
                let token = self.peek();
                let found = Found::syntax(
                    token.span,
                    format!("{} where `then` was expected", self.shown(token)),
                )
                .hint("as a value it is `if CONDITION then VALUE else VALUE`; as a step, `if CONDITION { }`");
                return self.stop(found);
            }
            self.bump();
            let then = self.value()?;
            if !self.is_word(0, "else") {
                let token = self.peek();
                let found = Found::syntax(
                    token.span,
                    format!("{} where `else` was expected", self.shown(token)),
                )
                .hint("an `if` that is a value always has its `else`");
                return self.stop(found);
            }
            self.bump();
            arms.push((test, then));
        }
        let otherwise = Box::new(self.value()?);
        Ok(Value {
            span: start.to(otherwise.span),
            kind: ValueKind::If { arms, otherwise },
        })
    }

    /// `or = and { "or" and }`
    fn or(&mut self) -> Read<Value> {
        // In the `when` of a rule, `NAME => VALUE` is the condition and the rule's value.
        let of_rule = self.when_open == Some(self.open);
        if self.peek().kind == Kind::Word && self.is_mark(1, Mark::Arrow) && !of_rule {
            let span = self.peek().span.to(self.ahead(1).span);
            return self.stop(Found::syntax(span, "a function is no value").hint(
                "`NAME => VALUE` stands only as an argument of a function of the language that takes one, as `sort(list, by=x => len(x))`",
            ));
        }
        let first = self.and()?;
        if !(self.is_word(0, "or") || self.is_mark(0, Mark::OrOr)) {
            return Ok(first);
        }
        let mut all = vec![first];
        while self.is_word(0, "or") || self.is_mark(0, Mark::OrOr) {
            let token = self.bump();
            if token.kind != Kind::Word {
                self.found(Found::syntax(token.span, "`||` is `or`").fix("or"));
            }
            all.push(self.and()?);
        }
        Ok(Value {
            span: all[0].span.to(self.last()),
            kind: ValueKind::Or(all),
        })
    }

    /// `and = not { "and" not }`
    fn and(&mut self) -> Read<Value> {
        let first = self.not()?;
        if !(self.is_word(0, "and") || self.is_mark(0, Mark::AndAnd)) {
            return Ok(first);
        }
        let mut all = vec![first];
        while self.is_word(0, "and") || self.is_mark(0, Mark::AndAnd) {
            let token = self.bump();
            if token.kind != Kind::Word {
                self.found(Found::syntax(token.span, "`&&` is `and`").fix("and"));
            }
            all.push(self.not()?);
        }
        Ok(Value {
            span: all[0].span.to(self.last()),
            kind: ValueKind::And(all),
        })
    }

    /// `not = "not" not | test`
    fn not(&mut self) -> Read<Value> {
        let start = self.peek().span;
        let mut times = 0;
        loop {
            if self.is_word(0, "not") {
                self.bump();
            } else if self.is_mark(0, Mark::Bang) {
                let token = self.bump();
                let fix = if self.joined_to(token.span) {
                    "not "
                } else {
                    "not"
                };
                self.found(Found::syntax(token.span, "`!` is `not`").fix(fix));
            } else {
                break;
            }
            times += 1;
        }
        let value = self.test()?;
        if times == 0 {
            return Ok(value);
        }
        Ok(Value {
            span: start.to(value.span),
            kind: ValueKind::Not {
                times,
                value: Box::new(value),
            },
        })
    }

    /// Whether the next token begins where a span ends.
    fn joined_to(&self, span: Span) -> bool {
        self.peek().span.start == span.end
    }

    /// `test = default [ compare default ]`
    fn test(&mut self) -> Read<Value> {
        let left = self.default()?;
        let token = self.peek();
        let compare = match token.kind {
            Kind::Mark(Mark::Equal) => Compare::Equal,
            Kind::Mark(Mark::NotEqual) => Compare::NotEqual,
            Kind::Mark(Mark::Less) => Compare::Less,
            Kind::Mark(Mark::LessEqual) => Compare::LessEqual,
            Kind::Mark(Mark::Greater) => Compare::Greater,
            Kind::Mark(Mark::GreaterEqual) => Compare::GreaterEqual,
            // One `=` after a whole value, on its line, was meant as a comparison.
            Kind::Mark(Mark::Is) if self.here() => {
                self.found(
                    Found::syntax(token.span, "`=` gives a name its value, and `==` compares")
                        .fix("=="),
                );
                Compare::Equal
            }
            // `in=VALUE`, where the name of an argument was meant.
            Kind::Word
                if self.is_mark(1, Mark::Is) && super::NEVER.contains(&self.text_of(token)) =>
            {
                let message = format!(
                    "`{}` is a word of the language, and cannot be the name of an argument",
                    self.text_of(token)
                );
                return self.stop(Found::syntax(token.span, message));
            }
            Kind::Word => match self.text_of(token) {
                "in" => Compare::In,
                "starts" => Compare::Starts,
                "ends" => Compare::Ends,
                "matches" => Compare::Matches,
                // A line that begins with `not` is a new one.
                "not" if self.is_word(1, "in") && self.here() => {
                    self.bump();
                    Compare::NotIn
                }
                _ => return Ok(left),
            },
            _ => return Ok(left),
        };
        self.bump();
        let right = self.default()?;
        // `0 <= x < 10` of another language: a comparison compares two values. Where
        // both are of size and the middle is a name, a place or a number, the fix
        // writes it twice; a middle that is computed would be computed twice.
        let size = |kind: Kind| {
            matches!(
                kind,
                Kind::Mark(Mark::Less | Mark::LessEqual | Mark::Greater | Mark::GreaterEqual)
            )
        };
        let next = self.peek();
        if self.here()
            && (size(next.kind) || matches!(next.kind, Kind::Mark(Mark::Equal | Mark::NotEqual)))
        {
            self.bump();
            let last = self.default()?;
            let plain = match &right.kind {
                ValueKind::Name(_)
                | ValueKind::Int(_)
                | ValueKind::Num(_)
                | ValueKind::Duration(_) => true,
                ValueKind::Piece { .. } => !right.span.of(self.source).contains('('),
                _ => false,
            };
            let found = Found::syntax(
                left.span.to(last.span),
                "a comparison goes on with another: each compares two values",
            );
            let found = if size(token.kind) && size(next.kind) && plain {
                let middle = right.span.of(self.source);
                found.fix(format!(
                    "{} {} {middle} and {middle} {} {}",
                    left.span.of(self.source),
                    token.span.of(self.source),
                    next.span.of(self.source),
                    last.span.of(self.source),
                ))
            } else {
                found.hint("`a < b and b < c` says both; a middle that is computed is named first, with `let`")
            };
            self.found(found);
        }
        let span = left.span.to(right.span);
        Ok(Value {
            span,
            kind: ValueKind::Test {
                left: Box::new(left),
                compare,
                right: Box::new(right),
            },
        })
    }

    /// `default = sum { "??" sum }`
    pub(super) fn default(&mut self) -> Read<Value> {
        let (first, mut beside) = self.sum()?;
        if !self.is_mark(0, Mark::Default) {
            return Ok(first);
        }
        let mut all = vec![first];
        while self.is_mark(0, Mark::Default) {
            self.bump();
            let (next, bare) = self.sum()?;
            beside |= bare;
            all.push(next);
        }
        let span = all[0].span.to(self.last());
        // `a + b ?? c` is read in two ways, and one of them loses `a` without a word:
        // the text says with brackets which it means. A `-` before a value is no such
        // mark, and what stands in brackets is one value.
        if beside {
            self.found(
                Found::syntax(
                    span,
                    "`??` stands beside `+`, `-`, `*`, `/` or `%` with no bracket between them",
                )
                .hint("brackets say which is meant: `(a + b) ?? c` gives `c` where the whole of `a + b` is not there, and `a + (b ?? c)` where `b` is not"),
            );
        }
        Ok(Value {
            span,
            kind: ValueKind::Default(all),
        })
    }

    /// `sum = product { ( "+" | "-" ) product }`, and whether one of its operators or
    /// of its products' stands at this level, outside any bracket.
    fn sum(&mut self) -> Read<(Value, bool)> {
        let (first, mut bare) = self.product()?;
        let mut rest = Vec::new();
        loop {
            // A line that begins with `-` is a new one, since a value may begin with it.
            let operator = match self.peek().kind {
                Kind::Mark(Mark::Plus) => Operator::Add,
                Kind::Mark(Mark::Minus) if self.here() => Operator::Subtract,
                _ => break,
            };
            self.bump();
            rest.push((operator, self.product()?.0));
        }
        bare |= !rest.is_empty();
        Ok((self.chain(first, rest), bare))
    }

    /// `product = unary { ( "*" | "/" | "%" ) unary }`, and whether an operator of it
    /// stands at this level.
    fn product(&mut self) -> Read<(Value, bool)> {
        let first = self.unary()?;
        let mut rest = Vec::new();
        loop {
            let operator = match self.peek().kind {
                Kind::Mark(Mark::Star) => Operator::Multiply,
                Kind::Mark(Mark::Slash) => Operator::Divide,
                Kind::Mark(Mark::Percent) => Operator::Remainder,
                _ => break,
            };
            self.bump();
            rest.push((operator, self.unary()?));
        }
        let bare = !rest.is_empty();
        Ok((self.chain(first, rest), bare))
    }

    fn chain(&self, first: Value, rest: Vec<(Operator, Value)>) -> Value {
        if rest.is_empty() {
            return first;
        }
        Value {
            span: first.span.to(self.last()),
            kind: ValueKind::Chain {
                first: Box::new(first),
                rest,
            },
        }
    }

    /// `unary = [ "-" ] piece`
    pub(super) fn unary(&mut self) -> Read<Value> {
        if !self.is_mark(0, Mark::Minus) {
            return self.piece();
        }
        let minus = self.bump();
        // The least int has no positive of its own, so it is read with its sign.
        if self.peek().kind == Kind::Int && whole(self.text_of(self.peek())) == Some(1 << 63) {
            let token = self.bump();
            let least = Value {
                kind: ValueKind::Int(i64::MIN),
                span: minus.span.to(token.span),
            };
            return self.places(least);
        }
        // Nor has the least duration, in whichever unit it is written.
        if self.peek().kind == Kind::Duration && self.micros(self.peek().span) == Some(1 << 63) {
            let token = self.bump();
            let least = Value {
                kind: ValueKind::Duration(Duration(i64::MIN)),
                span: minus.span.to(token.span),
            };
            return self.places(least);
        }
        if self.is_mark(0, Mark::Minus) {
            let span = minus.span.to(self.peek().span);
            return self.stop(
                Found::syntax(span, "two `-` before a value")
                    .hint("write the value, or put it in brackets: -(-x)"),
            );
        }
        let value = self.piece()?;
        Ok(Value {
            span: minus.span.to(value.span),
            kind: ValueKind::Negative(Box::new(value)),
        })
    }

    /// `piece = atom { "." word | "[" value "]" }`
    fn piece(&mut self) -> Read<Value> {
        let base = self.atom()?;
        self.places(base)
    }

    fn places(&mut self, base: Value) -> Read<Value> {
        let mut places = Vec::new();
        while self.here() {
            if self.is_mark(0, Mark::Dot) {
                self.bump();
                places.push(Place::Field(self.word_after_dot()?));
            } else if self.is_mark(0, Mark::SquareOpen) {
                self.bump();
                places.push(Place::At(self.value_inside()?));
                if self.is_mark(0, Mark::Comma) {
                    let comma = self.peek();
                    return self.stop(
                        Found::syntax(comma.span, "`,` where `]` was expected").hint(
                            "square brackets directly after a value name a place of it, as `xs[0]`; a list that is another argument has its name before it: NAME=[…]",
                        ),
                    );
                }
                self.mark(Mark::SquareClose, "`]`")?;
            } else {
                break;
            }
        }
        if places.is_empty() {
            return Ok(base);
        }
        // A function after a value and a dot, as other languages write it: `xs[0].trim()`.
        if let Some(Place::Field(word)) = places.last()
            && self.is_mark(0, Mark::RoundOpen)
            && word.span.end == self.peek().span.start
        {
            let before = Span {
                start: base.span.start,
                end: word.span.start,
            };
            let value = before
                .of(self.source)
                .trim_end()
                .trim_end_matches('.')
                .trim_end();
            let value = if value.len() <= 40 && !value.contains('\n') {
                value
            } else {
                "VALUE"
            };
            let empty = self.is_mark(1, Mark::RoundClose);
            let hint = match here(&word.text) {
                Some(here) => here.hint_after(value, empty),
                None => format!("`{}({value}{})`", word.text, if empty { "" } else { ", …" }),
            };
            let message = format!(
                "`{}` after a dot is a field of the value, and no function: a function stands before its value",
                word.text
            );
            return self.stop(Found::error(Code::NoFunction, word.span, message).hint(hint));
        }
        Ok(Value {
            span: base.span.to(self.last()),
            kind: ValueKind::Piece {
                base: Box::new(base),
                places,
            },
        })
    }

    /// The places after the name of a `set`: `set a.b[k] = v`. A dot stands on the line
    /// of what it follows, as in a value: a name is written on one line.
    pub(super) fn set_places(&mut self) -> Read<Vec<Place>> {
        let mut places = Vec::new();
        loop {
            if self.is_mark(0, Mark::Dot) && self.here() {
                self.bump();
                places.push(Place::Field(self.word_after_dot()?));
            } else if self.is_mark(0, Mark::SquareOpen) {
                self.bump();
                places.push(Place::At(self.value_inside()?));
                self.mark(Mark::SquareClose, "`]`")?;
            } else {
                return Ok(places);
            }
        }
    }

    pub(super) fn atom(&mut self) -> Read<Value> {
        let token = self.peek();
        let kind = match token.kind {
            Kind::Int => {
                self.bump();
                let written = self.text_of(token);
                match whole(written).and_then(|int| i64::try_from(int).ok()) {
                    Some(int) => ValueKind::Int(int),
                    None => {
                        let hint = if written
                            .as_bytes()
                            .get(1)
                            .is_some_and(u8::is_ascii_alphabetic)
                        {
                            "an int has 64 bits with a sign: at most 0x7fff_ffff_ffff_ffff. The highest bit alone is `bit.left(1, 63)`, and every bit is `bit.not(0)`"
                        } else {
                            "an int has 64 bits with a sign: at most 9223372036854775807; with a point it is a num"
                        };
                        return self.stop(
                            Found::syntax(token.span, "this number is past the range of an int")
                                .hint(hint),
                        );
                    }
                }
            }
            Kind::Num => {
                self.bump();
                // A number that is too long to be held is read as one without an end.
                match plain(self.text_of(token)).parse().ok().and_then(Num::new) {
                    Some(num) => ValueKind::Num(num),
                    None => {
                        return self.stop(
                            Found::syntax(token.span, "this number is past the range of a num")
                                .hint(
                                    "a num has 64 bits: at most 309 digits stand before its point",
                                ),
                        );
                    }
                }
            }
            Kind::Duration => {
                self.bump();
                ValueKind::Duration(self.duration(token.span)?)
            }
            Kind::Text(text) => {
                self.bump();
                let double = self.text_of(token).starts_with('"');
                ValueKind::Text {
                    text: self.text_at(text),
                    double,
                }
            }
            Kind::Bytes(digits) => {
                self.bump();
                let digits = self.texts[digits as usize].as_bytes();
                let bits = |digit: u8| crate::functions::bits(digit).unwrap_or(0);
                let bytes = digits.as_chunks::<2>().0.iter();
                ValueKind::Bytes(bytes.map(|[a, b]| bits(*a) << 4 | bits(*b)).collect())
            }
            Kind::Pattern(text) => {
                self.bump();
                ValueKind::Pattern(self.text_at(text))
            }
            Kind::TextOpen => return self.text_with_values(),
            Kind::Mark(Mark::RoundOpen) => return self.round(),
            Kind::Mark(Mark::SquareOpen) => return self.square(),
            Kind::Mark(Mark::CurlyOpen) => return self.curly(),
            Kind::Word => return self.word_atom(),
            _ => return self.expected("a value"),
        };
        Ok(Value {
            kind,
            span: token.span,
        })
    }

    /// The text of a token. The table of texts keeps it: the reader goes back in two
    /// places and reads the same tokens again, and must find what it found before.
    pub(super) fn text_at(&self, text: u32) -> Box<str> {
        self.texts[text as usize].as_str().into()
    }

    /// A duration that is written: its number and its unit are one token. A whole
    /// number of a unit is the duration exactly, and one with a point is the nearest
    /// microsecond.
    pub(super) fn duration(&mut self, span: Span) -> Read<Duration> {
        if !UNITS
            .iter()
            .any(|(name, _)| span.of(self.source).ends_with(name))
        {
            return self.stop(Found::syntax(span, "this is no duration"));
        }
        match self.micros(span).map(i64::try_from) {
            Some(Ok(micros)) => Ok(Duration(micros)),
            _ => self.stop(
                Found::syntax(span, "this duration is past the range of a duration")
                    .hint("a duration counts microseconds in 64 bits: at most 106751991 days"),
            ),
        }
    }

    /// The microseconds of a written duration, or nothing where they are past every
    /// duration. They are counted in whole numbers, with no number with a point
    /// between, so that every duration is read as it is written: one with a point is
    /// the nearest microsecond, and half of one is the microsecond above.
    fn micros(&self, span: Span) -> Option<i128> {
        let written = plain(span.of(self.source));
        let split = written
            .find(|c: char| c.is_ascii_alphabetic())
            .unwrap_or(written.len());
        let (number, unit) = written.split_at(split);
        let (_, milliseconds) = UNITS.iter().find(|(name, _)| *name == unit)?;
        let size = i128::from(milliseconds * Duration::MILLISECOND);
        let (whole, part) = number.split_once('.').unwrap_or((number, ""));
        let whole = i128::from(whole.parse::<u64>().ok()?);
        // The part after the point times the unit, digit by digit from the last:
        // what is carried past the point is whole microseconds, and the first digit
        // after it says which microsecond is nearer.
        let (mut carried, mut first) = (0, 0);
        for digit in part.bytes().rev() {
            let product = i128::from(digit - b'0') * size + carried;
            (carried, first) = (product / 10, product % 10);
        }
        Some(whole * size + carried + i128::from(first >= 5))
    }

    /// `f"…"`: its plain pieces and its values, in order.
    fn text_with_values(&mut self) -> Read<Value> {
        let open = self.bump();
        let mut parts = Vec::new();
        loop {
            let token = self.bump();
            match token.kind {
                // Of a line of a text block nothing may be left but its margin.
                Kind::TextPiece(text) => match self.text_at(text) {
                    text if text.is_empty() => {}
                    text => parts.push(TextPart::Text(text)),
                },
                Kind::ValueOpen(is_aligned) => {
                    if is_aligned && let Some(TextPart::Text(text)) = parts.last_mut() {
                        let text = std::mem::take(text);
                        parts.pop();
                        parts.push(TextPart::Aligns(text));
                    }
                    if self.peek().kind == Kind::ValueClose {
                        let span = token.span.to(self.peek().span);
                        self.found(
                            Found::syntax(span, "empty braces in a text with values")
                                .hint("a brace of the text itself is written `{{`, and `{VALUE}` puts a value in"),
                        );
                    } else {
                        match self.value_inside() {
                            Ok(value) => {
                                parts.push(TextPart::Value(value));
                            }
                            Err(stop) => {
                                self.close_text();
                                return Err(stop);
                            }
                        }
                    }
                    if self.peek().kind != Kind::ValueClose {
                        let extra = self.peek();
                        let message = format!(
                            "{} after the value in the braces of a text",
                            self.shown(extra)
                        );
                        self.found(
                            Found::syntax(extra.span, message)
                                .hint("one value stands between `{` and `}`"),
                        );
                        self.close_text();
                        return Err(super::Stop);
                    }
                    self.bump();
                }
                Kind::TextClose => {
                    return Ok(Value {
                        kind: ValueKind::TextWith(parts),
                        span: open.span.to(token.span),
                    });
                }
                _ => {
                    // The tokens of a text with values end with its closing quote.
                    return Ok(Value {
                        kind: ValueKind::TextWith(parts),
                        span: open.span.to(self.last()),
                    });
                }
            }
        }
    }

    /// After an error inside a text with values: passes over the rest of the text, so
    /// that what follows it is read as what it is.
    fn close_text(&mut self) {
        let mut inside = 1u32;
        loop {
            match self.peek().kind {
                Kind::End => return,
                Kind::TextOpen => inside += 1,
                Kind::TextClose => {
                    inside -= 1;
                    if inside == 0 {
                        self.bump();
                        return;
                    }
                }
                _ => {}
            }
            self.bump();
        }
    }

    /// `"(" body ")"`: a value in brackets, with the names that a `let` at its head gives.
    fn round(&mut self) -> Read<Value> {
        let open = self.bump();
        self.open += 1;
        let body = self.round_inside();
        self.open -= 1;
        let (body, is_built) = body?;
        let close = self.mark(Mark::RoundClose, "`)`")?;
        let span = open.span.to(close.span);
        if is_built {
            let inside = Span {
                start: open.span.end,
                end: close.span.start,
            };
            let written = format!("[{}]", inside.of(self.source));
            self.found(Found::syntax(span, SQUARE).fix(written));
        }
        if body.lets.is_empty() {
            // The brackets belong to the value, so that its span holds them.
            return Ok(Value {
                kind: body.value.kind,
                span,
            });
        }
        Ok(Value {
            kind: ValueKind::Body(Box::new(body)),
            span,
        })
    }

    /// What stands in round brackets, and whether it is a list that is built, as another
    /// language writes `(x * 2 for x in xs)`: after a value there no `for` could stand.
    fn round_inside(&mut self) -> Read<(Body, bool)> {
        let body = self.body()?;
        if !(body.lets.is_empty() && self.is_word(0, "for")) {
            return Ok((body, false));
        }
        let start = body.value.span;
        let built = self.built(None, body.value)?;
        let value = Value {
            kind: ValueKind::Build(Box::new(built)),
            span: start.to(self.last()),
        };
        Ok((
            Body {
                lets: Vec::new(),
                value,
            },
            true,
        ))
    }

    /// `body = { "let" word "=" value end } value`
    pub(super) fn body(&mut self) -> Read<Body> {
        let mut lets = Vec::new();
        while self.is_word(0, "let") {
            self.bump();
            let name = self.word("a name")?;
            self.mark(Mark::Is, "`=`")?;
            // A `let` ends with its line, also inside brackets.
            let open = std::mem::replace(&mut self.open, 0);
            let value = self.value();
            self.open = open;
            lets.push((name, value?));
            if self.is_mark(0, Mark::Semicolon) {
                self.bump();
            } else if !self.peek().first {
                let token = self.peek();
                let message = format!("{} after a `let` at the head of a value", self.shown(token));
                return self.stop(
                    Found::syntax(token.span, message)
                        .hint("such a `let` ends with its line, or at `;`"),
                );
            }
        }
        Ok(Body {
            lets,
            value: self.value()?,
        })
    }

    /// `"[" … "]"`: a written list, or one that is built with `for`.
    fn square(&mut self) -> Read<Value> {
        let open = self.bump();
        self.open += 1;
        let inside = self.square_inside();
        self.open -= 1;
        let kind = inside?;
        let close = self.mark(Mark::SquareClose, "`]`, or `,` and another element")?;
        Ok(Value {
            kind,
            span: open.span.to(close.span),
        })
    }

    fn square_inside(&mut self) -> Read<ValueKind> {
        if self.is_mark(0, Mark::SquareClose) {
            return Ok(ValueKind::List(Vec::new()));
        }
        self.no_spread("the elements of a list", "`[0] + xs` joins two lists")?;
        let first = self.value()?;
        if self.is_word(0, "for") {
            return Ok(ValueKind::Build(Box::new(self.built(None, first)?)));
        }
        let mut all = vec![first];
        while self.is_mark(0, Mark::Comma) {
            let comma = self.bump();
            if self.closes_after(comma, Mark::SquareClose, "element") {
                break;
            }
            self.no_spread("the elements of a list", "`[0] + xs` joins two lists")?;
            all.push(self.value()?);
        }
        Ok(ValueKind::List(all))
    }

    /// Tells of the marks that another language writes before a list or a record whose
    /// elements or fields it puts into this one: `...` and `..`, `*` and `**`. No value
    /// begins with one of them.
    fn no_spread(&mut self, of: &str, hint: &str) -> Read<()> {
        let first = self.peek();
        let (least, most) = match first.kind {
            Kind::Mark(Mark::Dot) => (2, 3),
            Kind::Mark(Mark::Star) => (1, 2),
            _ => return Ok(()),
        };
        let (mut span, mut count) = (first.span, 1);
        while count < most {
            let next = self.ahead(count);
            if next.kind != first.kind || next.span.start != span.end {
                break;
            }
            span = span.to(next.span);
            count += 1;
        }
        if count < least {
            return Ok(());
        }
        let message = format!("`{}` does not put {of} in here", span.of(self.source));
        self.stop(Found::syntax(span, message).hint(hint))
    }

    /// `for NAME in LIST where VALUE take VALUE`, after what is built for each element:
    /// a value, and before it the name of its field where a record is built.
    fn built(&mut self, key: Option<Value>, value: Value) -> Read<Build> {
        self.bump();
        let name = self.word("the name of an element")?;
        self.keyword("in")?;
        let list = self.value()?;
        let filter = self.filter()?;
        let take = if self.is_word(0, "take") {
            Some(self.after_word()?)
        } else {
            None
        };
        if self.is_word(0, "for") {
            let span = self.peek().span;
            let what = if key.is_some() { "record" } else { "list" };
            return self.stop(Found::syntax(span, format!("a second `for` in a {what}")).hint(
                format!("a {what} that is made goes through one list; the pairs of two are `flat([[[x, y] for y in b] for x in a])`"),
            ));
        }
        Ok(Build {
            key,
            value,
            name,
            list,
            filter,
            take,
        })
    }

    /// The `where` of a list that is gone through, with its value. An `if` in its
    /// place, as another language writes it, is told of with its fix: after the list
    /// nothing else could begin with that word.
    pub(super) fn filter(&mut self) -> Read<Option<Value>> {
        if self.is_word(0, "if") && self.here() {
            let token = self.peek();
            self.found(
                Found::syntax(
                    token.span,
                    "`where` says which elements have their turn: `if` chooses between two values",
                )
                .fix("where"),
            );
            return Ok(Some(self.after_word()?));
        }
        if self.is_word(0, "where") {
            Ok(Some(self.after_word()?))
        } else {
            Ok(None)
        }
    }

    /// Takes the word that stands here, and the value after it.
    pub(super) fn after_word(&mut self) -> Read<Value> {
        self.bump();
        self.value()
    }

    /// What an example is given: a value as any other, but that the keys of a record which
    /// begins here may be calls, `{file.read("a.txt"): "red"}`.
    pub(super) fn given(&mut self) -> Read<Value> {
        self.given_at = Some((self.at, InGiven::Names));
        self.value()
    }

    /// `"{" … "}"`: a written record, or one that is built with `for`.
    fn curly(&mut self) -> Read<Value> {
        let of_given = self.given_at.filter(|(at, _)| *at == self.at);
        let is_given = of_given.map(|(_, what)| what);
        let open = self.bump();
        self.open += 1;
        let inside = self.curly_inside(is_given);
        self.open -= 1;
        let kind = inside?;
        let close = self.mark(Mark::CurlyClose, "`}`, or `,` and another field")?;
        Ok(Value {
            kind,
            span: open.span.to(close.span),
        })
    }

    fn curly_inside(&mut self, is_given: Option<InGiven>) -> Read<ValueKind> {
        let mut fields = self.fields(is_given)?;
        if !self.is_word(0, "for") {
            return Ok(ValueKind::Record(fields));
        }
        let (Some(Field { key, value }), true) = (fields.pop(), fields.is_empty()) else {
            let span = self.peek().span;
            return self.stop(
                Found::syntax(span, "`for` after more than one field").hint(
                    "a record that is built has one field for each element: `{(KEY): VALUE for x in xs}`. A list of records is `[{a: x, b: y} for x in xs]`",
                ),
            );
        };
        // What the key would be without the brackets that it lacks: its text.
        let (key, bare) = match key {
            Key::Computed(key) => (key, None),
            Key::Use(call) => {
                self.found(computed_key(call.span, self.source));
                (call, None)
            }
            Key::Word(word) => {
                let name = ValueKind::Name(Name {
                    words: Words::One(word.clone()),
                });
                let key = Value {
                    kind: name,
                    span: word.span,
                };
                (key, Some(word))
            }
            Key::Text(word) => {
                let key = Value {
                    kind: ValueKind::Text {
                        text: word.text.clone(),
                        double: true,
                    },
                    span: word.span,
                };
                (key, Some(word))
            }
        };
        let mut build = self.built(Some(key), value)?;
        if let Some(bare) = bare {
            self.same_name(&mut build, &bare);
        }
        Ok(ValueKind::Build(Box::new(build)))
    }

    /// The key of a record that is built, where it has no round brackets: it would be
    /// the same name for each element. The name that the `for` gives can only be meant
    /// as a computed one, and gets its brackets.
    fn same_name(&mut self, build: &mut Build, bare: &Word) {
        let written = bare.span.of(self.source);
        let found = Found::syntax(
            bare.span,
            format!(
                "`{written}` is one name for every element: a name that is computed stands in round brackets"
            ),
        );
        if build.name.text == bare.text && !written.starts_with(['"', '\'']) {
            self.found(found.fix(format!("({written})")));
            return;
        }
        let of = Span {
            start: build.name.span.start,
            end: build.list.span.end,
        };
        let of = of.of(self.source);
        self.found(found.hint(format!(
            "`{{({written}): … for {of}}}` computes the name of each field, and `[{{{written}: …}} for {of}]` is a list of records"
        )));
        // No name is looked for that the text may not mean.
        build.key = Some(Value {
            kind: ValueKind::Text {
                text: bare.text.clone(),
                double: true,
            },
            span: bare.span,
        });
    }

    /// Whether a name of a field that is computed begins here without its round
    /// brackets: a text with values, or a word with a part or with arguments after it.
    fn bare_key(&self) -> bool {
        match self.peek().kind {
            Kind::TextOpen => true,
            Kind::Word => [Mark::Dot, Mark::RoundOpen, Mark::SquareOpen]
                .into_iter()
                .any(|mark| self.is_mark(1, mark)),
            _ => false,
        }
    }

    /// Whether a call stands here: a name, and round brackets behind it.
    fn is_call(&self) -> bool {
        let mut at = 0;
        while self.ahead(at).kind == Kind::Word {
            if self.is_mark(at + 1, Mark::RoundOpen) {
                return true;
            }
            if !self.is_mark(at + 1, Mark::Dot) {
                return false;
            }
            at += 2;
        }
        false
    }

    /// `name "(" [ word "=" ] written { "," [ word "=" ] written } [ "," ] ")"` in place of
    /// the name of a field: the calls that the value of the field is for.
    fn use_key(&mut self) -> Read<Key> {
        let call = self.atom()?;
        let ValueKind::Call { name, arguments } = &call.kind else {
            return self.expected("`:` after the name of a field");
        };
        if arguments.is_empty() {
            let name = Word {
                text: name.text().into(),
                span: call.span,
            };
            let message =
                "a call without arguments has no brackets: the name alone is for every call";
            let fix = match name.text.contains('.') {
                true => format!("\"{}\"", name.text),
                false => name.text.to_string(),
            };
            self.found(Found::syntax(call.span, message).fix(fix));
            return Ok(Key::Text(name));
        }
        let of_function = |argument: &Argument| match &argument.value {
            Given::Value(value) => computed(value),
            Given::Function { name, value } => Some(name.span.to(value.span)),
        };
        // A name that is computed has its brackets in any other record, and a call of a
        // function there is one.
        if let Some(span) = arguments.iter().find_map(of_function) {
            self.found(
                Found::syntax(
                    span,
                    "the arguments of a call for which something is given are written values",
                )
                .hint("a text, a number, a duration, `true`, `false`, `none`, or a list or a record of those"),
            );
        }
        Ok(Key::Use(call))
    }

    fn fields(&mut self, is_given: Option<InGiven>) -> Read<Vec<Field>> {
        let mut fields = Vec::new();
        while !self.is_mark(0, Mark::CurlyClose) {
            self.no_spread(
                "the fields of a record",
                "`merge(r, {b: 2})` has the fields of both, and of a name that both have the last one's",
            )?;
            let token = self.peek();
            let key = match token.kind {
                _ if is_given == Some(InGiven::Names) && self.is_call() => self.use_key()?,
                _ if self.bare_key() => {
                    // A comparison would take the `=` of `{p.id = 1}` for its own.
                    self.open += 1;
                    let key = self.default();
                    self.open -= 1;
                    let key = key?;
                    if !(self.is_mark(0, Mark::Colon) || self.is_mark(0, Mark::Is)) {
                        return self.expected("`:` after the name of a field");
                    }
                    self.found(computed_key(key.span, self.source));
                    Key::Computed(key)
                }
                Kind::Word => {
                    self.bump();
                    Key::Word(Word {
                        text: self.text_of(token).into(),
                        span: token.span,
                    })
                }
                Kind::Text(text) => {
                    self.bump();
                    Key::Text(Word {
                        text: self.text_at(text),
                        span: token.span,
                    })
                }
                Kind::Mark(Mark::RoundOpen) => {
                    self.bump();
                    let key = self.value_inside()?;
                    self.mark(Mark::RoundClose, "`)`")?;
                    Key::Computed(key)
                }
                // `{[k]: v}` of another language: one value in square brackets, and
                // `:` after them. A list that is written has no such place.
                Kind::Mark(Mark::SquareOpen) => {
                    let wrong = Found::syntax(
                        token.span,
                        format!("{} where the name of a field was expected", self.shown(token)),
                    )
                    .hint("a field is `NAME: VALUE`, `\"TEXT\": VALUE`, or `(VALUE): VALUE` for a name that is computed");
                    self.bump();
                    let Ok(key) = self.value_inside() else {
                        return self.stop(wrong);
                    };
                    if !(self.is_mark(0, Mark::SquareClose) && self.is_mark(1, Mark::Colon)) {
                        return self.stop(wrong);
                    }
                    let close = self.bump();
                    let inside = Span {
                        start: token.span.end,
                        end: close.span.start,
                    };
                    self.found(
                        Found::syntax(
                            token.span.to(close.span),
                            "a name that is computed stands in round brackets",
                        )
                        .fix(format!("({})", inside.of(self.source).trim())),
                    );
                    Key::Computed(key)
                }
                _ => {
                    return self.stop(
                        Found::syntax(token.span, format!("{} where the name of a field was expected", self.shown(token)))
                            .hint("a field is `NAME: VALUE`, `\"TEXT\": VALUE`, or `(VALUE): VALUE` for a name that is computed"),
                    );
                }
            };
            if self.is_mark(0, Mark::Is) {
                // The fix takes the space before the `=` with it: `{a = 1}` is `{a: 1}`.
                let after_key = Span {
                    start: self.last().end,
                    end: self.bump().span.end,
                };
                self.found(
                    Found::syntax(after_key, "a field of a record is `NAME: VALUE`").fix(":"),
                );
            } else {
                self.mark(Mark::Colon, "`:` after the name of a field")?;
            }
            let value = match is_given {
                Some(_) => self.outcome()?,
                None => self.value()?,
            };
            fields.push(Field { key, value });
            if !self.is_mark(0, Mark::Comma) {
                break;
            }
            let comma = self.bump();
            if self.closes_after(comma, Mark::CurlyClose, "field") {
                break;
            }
        }
        Ok(fields)
    }

    /// `outcome = value | "fails" value | "{" [ inner { "," inner } [ "," ] ] "}"`: what an
    /// example gives under a name. `fails` is a name there where no failure stands behind it.
    fn outcome(&mut self) -> Read<Value> {
        if self.is_word(0, "fails") && self.begins_failure(1) {
            let word = self.bump();
            let failure = self.value()?;
            return Ok(Value {
                span: word.span.to(failure.span),
                kind: ValueKind::Fails(Box::new(failure)),
            });
        }
        self.given_at = Some((self.at, InGiven::Words));
        self.value()
    }

    /// Whether a text or a record begins here: a failure is one of them.
    fn begins_failure(&self, at: usize) -> bool {
        let kind = self.ahead(at).kind;
        matches!(
            kind,
            Kind::Text(_) | Kind::TextOpen | Kind::Mark(Mark::CurlyOpen)
        )
    }

    /// An atom that begins with a word: a written `true`, a search of a list, a name, or
    /// a function with its arguments.
    fn word_atom(&mut self) -> Read<Value> {
        let token = self.peek();
        let text = self.text_of(token);
        let written = match text {
            "true" => Some(ValueKind::Bool(true)),
            "false" => Some(ValueKind::Bool(false)),
            "none" => Some(ValueKind::None),
            _ => None,
        };
        if let Some(kind) = written {
            self.bump();
            return Ok(Value {
                kind,
                span: token.span,
            });
        }
        let quantity = match text {
            "any" => Some(Quantity::Any),
            "all" => Some(Quantity::All),
            "count" => Some(Quantity::Count),
            "first" => Some(Quantity::First),
            _ => None,
        };
        if let Some(quantity) = quantity
            && self.ahead(1).kind == Kind::Word
            && self.is_word(2, "in")
        {
            self.bump();
            let name = self.word("the name of an element")?;
            self.keyword("in")?;
            // The list may be a search in its turn, with no bracket between them: it
            // stands one deeper, as a value in brackets does.
            self.enter()?;
            let list = self.default();
            self.depth -= 1;
            let list = list?;
            let filter = self.filter()?;
            let search = Search {
                quantity,
                name,
                list,
                filter,
            };
            return Ok(Value {
                span: token.span.to(self.last()),
                kind: ValueKind::Search(Box::new(search)),
            });
        }
        if NEVER.contains(&text) {
            self.met.push(Met {
                span: token.span,
                names: false,
            });
            return self.expected("a value");
        }
        if text == "match" && self.is_match() {
            let message = "a `match` that is a part of another value stands in brackets";
            return self.stop(
                Found::syntax(token.span, message)
                    .hint("`(match VALUE { … })`, or a `let` before it"),
            );
        }
        let name = self.name("a name")?;
        if !(self.is_mark(0, Mark::RoundOpen) && self.here()) {
            return Ok(Value {
                span: name.span(),
                kind: ValueKind::Name(name),
            });
        }
        self.bump();
        self.open += 1;
        let arguments = self.arguments(name.span());
        self.open -= 1;
        let arguments = arguments?;
        let close = self.mark(Mark::RoundClose, "`)`, or `,` and another argument")?;
        Ok(Value {
            span: name.span().to(close.span),
            kind: ValueKind::Call { name, arguments },
        })
    }

    /// `[ argument { "," argument } [ "," ] ]`, where `argument = [ word "=" ] ( value | word "=>" value )`
    /// of the function, the fact or the answer whose name stands there.
    pub(super) fn arguments(&mut self, of: Span) -> Read<Vec<Argument>> {
        let mut arguments = Vec::new();
        while !self.is_mark(0, Mark::RoundClose) {
            let name = if self.peek().kind == Kind::Word && self.is_mark(1, Mark::Is) {
                let name = self.word("the name of an argument")?;
                self.bump();
                Some(name)
            } else {
                None
            };
            let value = if self.peek().kind == Kind::Word && self.is_mark(1, Mark::Arrow) {
                let name = self.word("the name that the function gives its element")?;
                self.bump();
                Given::Function {
                    name,
                    value: self.value()?,
                }
            } else {
                let value = self.value()?;
                Given::Value(if self.is_word(0, "for") {
                    self.built_as_argument(of, value)?
                } else {
                    value
                })
            };
            // Most uses have one, and a list that is pushed to takes places for four at once.
            if arguments.is_empty() {
                arguments.reserve_exact(1);
            }
            arguments.push(Argument { name, value });
            if !self.is_mark(0, Mark::Comma) {
                break;
            }
            let comma = self.bump();
            if self.closes_after(comma, Mark::RoundClose, "argument") {
                break;
            }
        }
        Ok(arguments)
    }

    /// `sum(x * 2 for x in xs)` of another language: a list that is built and stands as an
    /// argument without its square brackets. Its fix writes them, but not where the name
    /// is one that searches a list: `any([…])` would be as wrong, and what is meant has no
    /// brackets at all.
    fn built_as_argument(&mut self, of: Span, value: Value) -> Read<Value> {
        let start = value.span;
        let built = self.built(None, value)?;
        let span = start.to(self.last());
        let word = of.of(self.source);
        if let "any" | "all" | "count" | "first" = word {
            let message = format!("`{word}` begins a search of a list, and is no function");
            let hint = format!(
                "a search has no brackets: `{}`",
                self.search_meant(word, &built)
                    .unwrap_or_else(|| format!("{word} x in LIST where CONDITION"))
            );
            return self.stop(Found::error(Code::NoFunction, of, message).hint(hint));
        }
        self.found(Found::syntax(span, SQUARE).fix(format!("[{}]", span.of(self.source))));
        Ok(Value {
            kind: ValueKind::Build(Box::new(built)),
            span,
        })
    }

    /// The search that `any(x > 0 for x in xs)` or `first(x for x in xs if x > 0)` means,
    /// where that is short and is said by the parts as they are written. `None` for the
    /// others: what a list is built of, and which of its elements are left out, is then no
    /// one condition.
    fn search_meant(&self, word: &str, built: &Build) -> Option<String> {
        let same = |value: &Value| value.span.of(self.source) == &*built.name.text;
        let condition = match (word, &built.filter) {
            _ if built.take.is_some() => return None,
            ("any" | "all", None) => &built.value,
            ("count" | "first", Some(filter)) if same(&built.value) => filter,
            _ => return None,
        };
        let (list, condition) = (
            built.list.span.of(self.source),
            condition.span.of(self.source),
        );
        let search = format!("{word} {} in {list} where {condition}", built.name.text);
        (search.len() <= 80 && !search.contains('\n')).then_some(search)
    }
}

/// What is said of a list that is built where no square brackets stand.
const SQUARE: &str = "a list that is built stands in square brackets";

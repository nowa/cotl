//! Steps: what uses actions, and the words that order such uses.

use super::{Parser, Read, Stop, other_language};
use crate::finding::{Code, Found};
use crate::span::Span;
use crate::token::{Kind, Mark};
use crate::tree::{Block, Call, Each, Else, Retry, Step, StepKind, Value};

/// The words that begin a step and are the language's there.
const STEP_WORDS: [&str; 13] = [
    "let", "set", "if", "for", "while", "wait", "defer", "return", "stop", "break", "continue",
    "fail", "retry",
];

impl Parser<'_> {
    /// `block = "{" { step end } "}"`
    pub(super) fn block(&mut self) -> Read<Block> {
        if self.is_mark(0, Mark::Colon) || matches!(self.word_ahead(0), Some("then" | "do")) {
            let token = self.peek();
            let message = format!("{} where `{{` was expected", self.shown(token));
            return self
                .stop(Found::syntax(token.span, message).hint("a block stands in `{` and `}`"));
        }
        let open = self.mark(Mark::CurlyOpen, "`{`")?;
        self.enter()?;
        let held = std::mem::replace(&mut self.open, 0);
        let mut steps = Vec::new();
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
            match self.step() {
                Ok(step) => {
                    // Many blocks have one step, and a list that is pushed to takes places for
                    // four at once.
                    if steps.is_empty() {
                        steps.reserve_exact(1);
                    }
                    steps.push(step);
                    if !self.at_end() {
                        let token = self.peek();
                        let message = format!("{} after the end of a step", self.shown(token));
                        let hint = self.match_before();
                        self.found(
                            Found::syntax(token.span, message)
                                .hint(hint.unwrap_or("a step ends with its line, or at `;`")),
                        );
                        self.skip(from);
                    }
                }
                Err(Stop) => self.skip(from),
            }
        };
        self.open = held;
        self.depth -= 1;
        if !closed {
            return self.stop(Found::syntax(open.span, "this `{` is not closed"));
        }
        let close = self.bump();
        if let Some(Step {
            kind: StepKind::Defer(_),
            span,
        }) = steps.last()
        {
            self.found(
                Found::warning(
                    Code::DeferLast,
                    *span,
                    "a `defer` that is the last step of its block is done at once",
                )
                .hint("it stands in the block outside, before the steps that it is to follow"),
            );
        }
        // A step is large, and the list has places for up to twice as many as there are.
        steps.shrink_to_fit();
        Ok(Block {
            steps,
            span: open.span.to(close.span),
        })
    }

    /// The steps of a loop.
    fn loop_block(&mut self) -> Read<Block> {
        self.loops += 1;
        let block = self.block();
        self.loops -= 1;
        block
    }

    pub(super) fn step(&mut self) -> Read<Step> {
        let token = self.peek();
        let Some(word) = self.word_ahead(0) else {
            let found = Found::syntax(
                token.span,
                format!("{} where a step was expected", self.shown(token)),
            );
            let found = match token.kind {
                Kind::Mark(Mark::Plus | Mark::Star | Mark::Slash | Mark::Percent | Mark::Default) => {
                    found.hint("an operator at the head of a line goes on with the value above, and there is none")
                }
                Kind::Text(_) | Kind::Bytes(_) | Kind::Int | Kind::Num | Kind::Mark(Mark::RoundOpen | Mark::SquareOpen) => {
                    found.hint("a step uses an action by its name; a value alone does nothing")
                }
                // The step above was complete at the end of its line.
                Kind::Mark(Mark::Is) => {
                    found.hint("an argument is NAME=VALUE, with its `=` on the line of its name")
                }
                _ => found,
            };
            return self.stop(found);
        };
        // A name with dots is a name, whatever its first word is.
        let dotted = self.is_mark(1, Mark::Dot) && self.joined(0);
        // A line that begins with the list of a call goes on the call above it, and is
        // read with that call: here none stands above, or it has its list already.
        if !dotted && self.each_ahead() {
            return self.stop(
                Found::syntax(
                    token.span,
                    "`each` goes on the call before it, and no call that takes it stands there",
                )
                .hint("`ACTION ARGUMENTS each NAME in LIST` uses the action once for each element"),
            );
        }
        let kind = if word == "match" && self.is_match() {
            self.match_step()?
        } else if dotted || !STEP_WORDS.contains(&word) {
            self.call_step(word)?
        } else {
            match word {
                "let" => self.let_step()?,
                "set" => {
                    self.bump();
                    self.set_step(token.span)?
                }
                "if" => self.if_step()?,
                "for" => self.for_step()?,
                "while" => {
                    self.bump();
                    let test = self.value()?;
                    StepKind::While {
                        test,
                        block: self.loop_block()?,
                    }
                }
                "wait" => self.wait_step()?,
                "defer" => self.defer_step()?,
                "return" => self.return_step()?,
                "stop" => {
                    self.bump();
                    self.refuse_in_defer(token.span, "stop")?;
                    if self.in_function {
                        return self.not_in_function(
                            token.span,
                            "`stop` ends a run",
                            "a function gives its value with `return`",
                        );
                    }
                    StepKind::Stop
                }
                "break" => {
                    self.bump();
                    if self.loops == 0 {
                        let message = if self.in_defer {
                            "`break` would leave the `defer`: it ends a loop inside it, and nothing else"
                        } else {
                            "`break` outside a loop: it ends the `for` or the `while` that it stands in"
                        };
                        return self.stop(Found::syntax(token.span, message));
                    }
                    StepKind::Break
                }
                "continue" => {
                    self.bump();
                    if self.loops == 0 {
                        let message = if self.in_defer {
                            "`continue` would leave the `defer`: it ends a turn of a loop inside it, and nothing else"
                        } else {
                            "`continue` outside a loop: it ends the turn of the `for` or the `while` that it stands in"
                        };
                        return self.stop(Found::syntax(token.span, message));
                    }
                    StepKind::Continue
                }
                "fail" => {
                    self.bump();
                    if self.at_end() {
                        return self.stop(
                            Found::syntax(token.span, "`fail` says what failed")
                                .hint("`fail \"MESSAGE\"`, or `fail failed` in an `else` to pass a failure on"),
                        );
                    }
                    StepKind::Fail(self.value()?)
                }
                _ => {
                    return self.stop(Found::syntax(token.span, "`retry` begins no step").hint(
                        "it stands after the arguments of a call: `NAME ARGUMENTS retry 2 wait 5s`",
                    ));
                }
            }
        };
        Ok(Step {
            kind,
            span: token.span.to(self.last()),
        })
    }

    fn let_step(&mut self) -> Read<StepKind> {
        self.bump();
        let name = self.word("a name")?;
        self.mark(Mark::Is, "`=`")?;
        Ok(StepKind::Let {
            name,
            value: self.value()?,
        })
    }

    /// `"set" word { "[" value "]" | "." word } ( "=" | "+=" ) value`, after its first word.
    fn set_step(&mut self, start: Span) -> Read<StepKind> {
        let name = self.word("the name that is given a new value")?;
        let places = self.set_places()?;
        let target = name.span.to(self.last());
        let token = self.peek();
        let add = match token.kind {
            Kind::Mark(Mark::Is) => false,
            Kind::Mark(Mark::Add) => true,
            Kind::Mark(Mark::Other(operator)) => {
                self.bump();
                let value = self.value()?;
                return self.written_out(start.to(value.span), target, operator, &value);
            }
            _ => return self.expected("`=` or `+=`"),
        };
        self.bump();
        Ok(StepKind::Set {
            name,
            places,
            add,
            value: self.value()?,
        })
    }

    /// The finding for `n -= 1` and its like, with the fix that writes it out.
    fn written_out<T>(&mut self, step: Span, target: Span, operator: u8, value: &Value) -> Read<T> {
        let (target, operator) = (target.of(self.source), operator as char);
        let written = value.span.of(self.source);
        // A value that is more than one piece keeps its meaning in brackets.
        let plain = !written.contains(|c: char| c.is_whitespace()) || written.starts_with('(');
        let written = if plain {
            written.to_owned()
        } else {
            format!("({written})")
        };
        self.stop(
            Found::syntax(
                step,
                format!("there is no `{operator}=`: only `+=` is written so"),
            )
            .fix(format!("set {target} = {target} {operator} {written}")),
        )
    }

    /// `if value block { "else" "if" value block } [ "else" block ]`
    fn if_step(&mut self) -> Read<StepKind> {
        self.bump();
        let mut arms = Vec::new();
        let mut otherwise = None;
        loop {
            let test = self.value()?;
            if self.is_word(0, "then") {
                let token = self.peek();
                return self.stop(
                    Found::syntax(token.span, "`then` belongs to an `if` that is a value")
                        .hint("as a step it is `if CONDITION { STEPS } else { STEPS }`"),
                );
            }
            arms.push((test, self.block()?));
            if let Some(word @ ("elif" | "elsif" | "elseif")) = self.word_ahead(0) {
                let token = self.bump();
                self.found(
                    Found::syntax(token.span, format!("`{word}` is `else if`")).fix("else if"),
                );
                continue;
            }
            // An `else` on the next line still belongs to this step.
            if !self.is_word(0, "else") {
                break;
            }
            self.bump();
            if self.is_word(0, "if") {
                self.bump();
                continue;
            }
            otherwise = Some(self.block()?);
            break;
        }
        Ok(StepKind::If { arms, otherwise })
    }

    /// `for word in value [ "where" value ] [ "take" value ] block`
    fn for_step(&mut self) -> Read<StepKind> {
        let start = self.bump();
        let name = self.word("the name of an element")?;
        self.keyword("in")?;
        let list = self.value()?;
        let filter = self.filter()?;
        let take = if self.is_word(0, "take") {
            Some(self.after_word()?)
        } else {
            None
        };
        // What a call for each element has, and a loop has not: the line is the list of
        // the call above it, which is said with `each`.
        if ["parallel", "concurrent", "as"]
            .iter()
            .any(|word| self.is_word(0, word))
        {
            // What is left of the call is passed over, so that the finding stands alone.
            if self.is_word(0, "parallel") || self.is_word(0, "concurrent") {
                self.after_word()?;
            }
            if self.is_word(0, "as") {
                self.bump();
                self.word("the name for what the action gave")?;
            }
            return self.stop(
                Found::syntax(
                    start.span,
                    "the list of a call is said with `each`: a `for` begins a loop with a block",
                )
                .fix("each"),
            );
        }
        // A line with a `for` and no block is read in two ways, and the finding says both.
        let other_block =
            self.is_mark(0, Mark::Colon) || matches!(self.word_ahead(0), Some("then" | "do"));
        if !self.is_mark(0, Mark::CurlyOpen) && !other_block {
            let token = self.peek();
            let message = format!("{} where `{{` was expected", self.shown(token));
            return self.stop(Found::syntax(token.span, message).hint(
                "a loop has its steps in `{` and `}`; the list of the call above is said with `each`, as `each NAME in LIST`",
            ));
        }
        Ok(StepKind::For {
            name,
            list,
            filter,
            take,
            block: self.loop_block()?,
        })
    }

    /// `wait value`, and `wait until value up to value [ else ( block | pass ) ]`
    fn wait_step(&mut self) -> Read<StepKind> {
        let wait = self.bump();
        self.refuse_in_defer(wait.span, "wait")?;
        if self.in_function {
            return self.not_in_function(
                wait.span,
                "`wait` lets time pass",
                "a function waits for nothing",
            );
        }
        if self.at_end() {
            return self.stop(
                Found::syntax(wait.span, "`wait` says for how long")
                    .hint("`wait 30s`, or `wait until VALUE up to 5m`"),
            );
        }
        // `until` is a name where nothing follows it on its line.
        if !(self.is_word(0, "until") && !self.ahead(1).first) {
            return Ok(StepKind::Wait(self.value()?));
        }
        self.bump();
        let test = self.value()?;
        if !(self.is_word(0, "up") && self.is_word(1, "to")) {
            let token = self.peek();
            return self.stop(
                Found::syntax(
                    token.span,
                    format!("{} where `up to` was expected", self.shown(token)),
                )
                .hint("a wait for a value has its limit: `wait until VALUE up to 5m`"),
            );
        }
        self.bump();
        self.bump();
        let limit = self.value()?;
        Ok(StepKind::WaitUntil {
            test,
            limit,
            otherwise: self.otherwise()?,
        })
    }

    /// `defer block`
    fn defer_step(&mut self) -> Read<StepKind> {
        let defer = self.bump();
        if self.in_defer {
            return self.stop(Found::syntax(defer.span, "a `defer` inside a `defer`"));
        }
        if self.in_function {
            return self.not_in_function(
                defer.span,
                "`defer` puts steps off",
                "a function has nothing to undo",
            );
        }
        let loops = std::mem::replace(&mut self.loops, 0);
        self.in_defer = true;
        // Other languages put a step off without brackets. What `block` says of `then` and
        // `do` stands for a `defer` too.
        let block = match self.word_ahead(0) {
            Some(word) if !self.at_end() && !matches!(word, "then" | "do") => {
                self.without_brackets()
            }
            _ => self.block(),
        };
        self.in_defer = false;
        self.loops = loops;
        Ok(StepKind::Defer(block?))
    }

    /// A step where a block stands, which is refused with its brackets as the fix.
    fn without_brackets(&mut self) -> Read<Block> {
        let span = self.step()?.span;
        let fix = format!("{{ {} }}", span.of(self.source));
        self.stop(Found::syntax(span, "`defer` takes a block, `defer { STEP }`").fix(fix))
    }

    fn return_step(&mut self) -> Read<StepKind> {
        let token = self.bump();
        self.refuse_in_defer(token.span, "return")?;
        if self.at_end() {
            let found = Found::syntax(token.span, "`return` gives a value").fix("return none");
            // What ends the action or the rule alone is never written as `stop`: in an
            // action that another uses, the steps that are left would not be done.
            return self.stop(if self.in_function {
                found
            } else {
                found.hint("`return none` ends this action or rule, and `stop` the whole run")
            });
        }
        Ok(StepKind::Return(self.value()?))
    }

    /// What is put off waits for nothing but its calls.
    fn refuse_in_defer(&mut self, span: Span, word: &str) -> Read<()> {
        if !self.in_defer {
            return Ok(());
        }
        self.stop(
            Found::syntax(span, format!("`{word}` inside a `defer`")).hint(
                "what is put off does its calls and nothing else: no wait, no return, no stop",
            ),
        )
    }

    fn not_in_function<T>(&mut self, span: Span, what: &str, why: &str) -> Read<T> {
        self.stop(
            Found::error(Code::NotHere, span, format!("{what}, and {why}"))
                .hint("a function only computes; what does steps is written as an action"),
        )
    }

    /// `[ "else" ( block | "pass" ) ]`, after a step that may fail. The `else` may stand
    /// on the next line.
    fn otherwise(&mut self) -> Read<Option<Else>> {
        if !self.is_word(0, "else") {
            return Ok(None);
        }
        self.bump();
        if self.is_word(0, "pass") {
            return Ok(Some(Else::Pass(self.bump().span)));
        }
        if self.is_word(0, "if") {
            let token = self.peek();
            return self.stop(
                Found::syntax(token.span, "the `else` after a step takes a block, or `pass`")
                    .hint("inside the block, `failed` is the failure: `else { if failed.code == \"timeout\" { … } }`"),
            );
        }
        Ok(Some(Else::Steps(self.block()?)))
    }

    /// A step that begins with a name: a call, or something of another language.
    fn call_step(&mut self, word: &str) -> Read<StepKind> {
        let (from, start) = (self.at, self.peek().span);
        let findings = self.findings.len();
        // A name that is given a value without `let` or `set`.
        if let Some(mark) = self.assigned() {
            return match mark {
                Mark::Add => {
                    let target = self.target()?;
                    let span = start.to(self.peek().span);
                    let fix = format!("set {} +=", target.of(self.source));
                    self.found(
                        Found::syntax(span, "`set` stands before a name that is given a new value")
                            .fix(fix),
                    );
                    self.at = from;
                    self.set_step(start)
                }
                Mark::Other(operator) => {
                    let target = self.target()?;
                    self.bump();
                    let value = self.value()?;
                    self.written_out(start.to(value.span), target, operator, &value)
                }
                _ => self.stop(
                    Found::syntax(
                        start,
                        format!("`{word}` is given a value without `let` or `set`"),
                    )
                    .hint(
                        "`let NAME = VALUE` gives a new name, and `set NAME = VALUE` changes one",
                    ),
                ),
            };
        }
        if self.in_function {
            let message = match other_language(word) {
                Some(other) => other.to_owned(),
                None => {
                    format!("`{word}` begins a step that uses an action, and a function uses none")
                }
            };
            return self.stop(
                Found::error(Code::NotHere, start, message)
                    .hint("a function only computes: `let`, `set`, `if`, `match`, `for`, `break`, `return` and `fail`; what does steps is written as an action"),
            );
        }
        match self.call() {
            Ok(call) => Ok(StepKind::Call(Box::new(call))),
            // The word is of another language: that says more than where the text stopped
            // being read.
            Err(Stop) => {
                if let Some(other) = other_language(word)
                    && !self.tokens[from + 1..]
                        .first()
                        .is_some_and(|next| next.kind == Kind::Mark(Mark::Dot))
                {
                    self.findings.truncate(findings);
                    self.found(Found::syntax(start, other));
                }
                Err(Stop)
            }
        }
    }

    /// The mark that gives a value, if the step that begins here is a name, its places
    /// and such a mark: `n = 1`, `seen[k] += 1`, `n -= 1`.
    fn assigned(&self) -> Option<Mark> {
        let mut by = 1;
        let mut square = 0u32;
        loop {
            let token = self.ahead(by);
            if token.kind == Kind::End || (token.first && square == 0) {
                return None;
            }
            match token.kind {
                Kind::Mark(Mark::SquareOpen) => square += 1,
                Kind::Mark(Mark::SquareClose) if square > 0 => square -= 1,
                _ if square > 0 => {}
                // The word after a dot stands on the line of its dot.
                Kind::Mark(Mark::Dot)
                    if self.ahead(by + 1).kind == Kind::Word
                        && self.ahead(by + 1).line == token.line =>
                {
                    by += 1;
                }
                Kind::Mark(mark @ (Mark::Add | Mark::Other(_))) => return Some(mark),
                // `NAME = VALUE` directly after the name; after places, a call has no such argument.
                Kind::Mark(Mark::Is) => return Some(Mark::Is),
                _ => return None,
            }
            by += 1;
        }
    }

    /// The name and the places before a mark that gives a value.
    fn target(&mut self) -> Read<Span> {
        let name = self.word("a name")?;
        self.set_places()?;
        Ok(name.span.to(self.last()))
    }

    /// `call = name [ value ] { word "=" value } [ "retry" value [ "wait" value ] ] [ each ]
    ///         [ "as" word ] [ "else" ( block | "pass" ) ]`
    fn call(&mut self) -> Read<Call> {
        let name = self.name("the name of an action")?;
        self.brackets(&name.span())?;
        let mut call = Call {
            name,
            main: None,
            unnamed: Vec::new(),
            arguments: Vec::new(),
            retry: None,
            each: None,
            result: None,
            otherwise: None,
        };
        // The argument without its name, and what stands after it without one.
        while self.value_ahead() {
            let value = self.value()?;
            if call.main.is_none() {
                call.main = Some(value);
            } else {
                call.unnamed.push(value);
            }
        }
        // Which parameter such a value is meant for is known once the action is found, and
        // the fix with it. Here the finding says what the grammar has.
        if let (Some(first), Some(last)) = (call.unnamed.first(), call.unnamed.last()) {
            let span = first.span.to(last.span);
            self.found(
                Found::syntax(span, "a second argument without its name")
                    .hint("a call takes one argument without its name, first, and the others as NAME=VALUE"),
            );
        }
        // A call goes on over the lines that begin with one of its parts.
        while self.argument_ahead() {
            let name = self.word("the name of an argument")?;
            self.bump();
            call.arguments.push((name, self.value()?));
        }
        if self.value_ahead() {
            let token = self.peek();
            return self.stop(
                Found::syntax(token.span, format!("{} after the arguments with names", self.shown(token)))
                    .hint("a call takes one argument without its name, first, and the others as NAME=VALUE"),
            );
        }
        if self.retry_ahead() {
            call.retry = Some(self.retry()?);
        }
        if self.each_ahead() {
            call.each = Some(self.each()?);
        } else if self.is_word(0, "for") && self.here() {
            // The word of a loop with a block, where the list of a call stands.
            let token = self.peek();
            self.found(
                Found::syntax(
                    token.span,
                    "the list of a call is said with `each`: a `for` begins a loop with a block",
                )
                .fix("each"),
            );
            call.each = Some(self.each()?);
        }
        // What belongs before the list and stands after it: the fix puts it before.
        if let Some(listed) = call.each.as_ref().map(|each| each.span)
            && self.retry_ahead()
            && call.retry.is_none()
        {
            let retry = self.retry()?;
            self.moved_before(
                listed,
                retry.span,
                "`retry` stands before the `each` of a call",
            );
            call.retry = Some(retry);
        }
        if self.is_word(0, "as") {
            let token = self.bump();
            call.result = Some(self.word("the name for what the action gave")?);
            let named = token.span.to(self.last());
            // What belongs before `as` and stands after it: the fix puts it before.
            if self.retry_ahead() && call.retry.is_none() {
                let retry = self.retry()?;
                self.moved_before(named, retry.span, "`retry` stands before `as`");
                call.retry = Some(retry);
            }
            let old = self.is_word(0, "for") && self.here();
            if (self.each_ahead() || old) && call.each.is_none() {
                let each = self.each()?;
                // The fix puts it before, with the word of a call where a `for` stood.
                let written = each.span.of(self.source);
                let listed = match written.strip_prefix("for") {
                    Some(rest) if old => format!("each{rest}"),
                    _ => written.to_owned(),
                };
                let fix = format!("{listed} {}", named.of(self.source));
                self.found(
                    Found::syntax(
                        named.to(each.span),
                        "the `each` of a call stands before `as`",
                    )
                    .fix(fix),
                );
                call.each = Some(each);
            }
        }
        call.otherwise = self.otherwise()?;
        Ok(call)
    }

    /// The finding that a part of a call stands after `as NAME`, with the fix that puts
    /// it before.
    fn moved_before(&mut self, named: Span, part: Span, message: &str) {
        let fix = format!("{} {}", part.of(self.source), named.of(self.source));
        self.found(Found::syntax(named.to(part), message).fix(fix));
    }

    /// Whether a value of the call stands here: on the line, and no other part of it.
    fn value_ahead(&self) -> bool {
        if !self.here() || self.at_end() {
            return false;
        }
        let token = self.peek();
        match token.kind {
            Kind::Word => {
                let word = self.text_of(token);
                !(self.argument_ahead()
                    || self.retry_ahead()
                    || self.each_ahead()
                    || matches!(
                        word,
                        "as" | "else" | "for" | "where" | "in" | "then" | "when" | "gives"
                    ))
            }
            Kind::Int
            | Kind::Num
            | Kind::Duration
            | Kind::Text(_)
            | Kind::Bytes(_)
            | Kind::Pattern(_)
            | Kind::TextOpen
            | Kind::Mark(
                Mark::RoundOpen | Mark::SquareOpen | Mark::CurlyOpen | Mark::Minus | Mark::Bang,
            ) => true,
            _ => false,
        }
    }

    /// `retry` is a word that is never a name: where it stands, a call says how often
    /// its action is used again.
    fn retry_ahead(&self) -> bool {
        self.is_word(0, "retry")
    }

    /// In a call, `each` with a name and `in` after it is the language's. A line that
    /// begins so goes on the call above it, since nothing else begins so: `in` is
    /// never a name, so no action is given an argument and then `in`.
    fn each_ahead(&self) -> bool {
        self.is_word(0, "each") && self.ahead(1).kind == Kind::Word && self.is_word(2, "in")
    }

    /// `"retry" value [ "wait" value ]`
    fn retry(&mut self) -> Read<Retry> {
        let retry = self.bump();
        let token = self.peek();
        let whole =
            "it is how many more times the action is used when it fails: a whole number, 0 or more";
        // A number with a point is no count, wherever it comes from.
        if token.kind == Kind::Num && self.here() {
            return self
                .stop(Found::syntax(token.span, "`retry` takes a whole number").hint(whole));
        }
        if !self.value_ahead() {
            return self.stop(
                Found::syntax(
                    retry.span,
                    "`retry` says how often, and nothing stands after it",
                )
                .hint(whole),
            );
        }
        let times = self.value()?;
        let wait = if self.is_word(0, "wait") && self.here() {
            let token = self.bump();
            self.refuse_in_defer(token.span, "wait")?;
            Some(self.value()?)
        } else {
            None
        };
        Ok(Retry {
            times,
            wait,
            span: retry.span.to(self.last()),
        })
    }

    /// `each = "each" word "in" value [ "where" value ] [ "take" value ]
    ///         [ ( "concurrent" | "parallel" ) value ]`
    fn each(&mut self) -> Read<Each> {
        let start = self.bump();
        let name = self.word("the name of an element")?;
        self.keyword("in")?;
        let list = self.value()?;
        let filter = self.filter()?;
        let take = if self.is_word(0, "take") {
            Some(self.after_word()?)
        } else {
            None
        };
        let apart = self.is_word(0, "parallel").then(|| self.peek().span);
        let most = if apart.is_some() || self.is_word(0, "concurrent") {
            Some(self.after_word()?)
        } else {
            None
        };
        if self.is_mark(0, Mark::CurlyOpen) {
            let token = self.peek();
            return self.stop(
                Found::syntax(token.span, "a block after the `each` of a call")
                    .hint("a loop with a block is a `for`, which begins its line: `for NAME in LIST { STEPS }`"),
            );
        }
        Ok(Each {
            name,
            list,
            filter,
            take,
            most,
            apart,
            span: start.span.to(self.last()),
        })
    }

    /// A step has no brackets round its arguments: `name()` and `name(a, b=1)` are told
    /// of, with the fix where there is one.
    fn brackets(&mut self, name: &Span) -> Read<()> {
        if !(self.is_mark(0, Mark::RoundOpen) && self.peek().span.start == name.end) {
            return Ok(());
        }
        if self.is_mark(1, Mark::RoundClose) {
            let span = self.bump().span.to(self.bump().span);
            self.found(Found::syntax(span, "a call without arguments has no brackets").fix(""));
            return Ok(());
        }
        // One value in brackets is an argument as any other. Commas, or names with `=`,
        // are the arguments of another language.
        let from = self.at;
        let findings = self.findings.len();
        let gave_up = self.gave_up;
        let open = self.bump();
        self.open += 1;
        let arguments = self.arguments(*name);
        self.open -= 1;
        let whole = arguments.is_ok() && self.is_mark(0, Mark::RoundClose);
        let several = match &arguments {
            Ok(arguments) => {
                arguments.len() > 1 || arguments.iter().any(|argument| argument.name.is_some())
            }
            Err(Stop) => false,
        };
        if !(whole && several) {
            // It is read again as a value in brackets, which says what is wrong with it.
            self.findings.truncate(findings);
            self.gave_up = gave_up;
            self.at = from;
            return Ok(());
        }
        let close = self.bump();
        let arguments = arguments.unwrap_or_default();
        let found = Found::syntax(
            open.span.to(close.span),
            "a step has no brackets round its arguments, and no commas between them",
        );
        // The fix is mechanical where at most the first argument has no name.
        let named_after_first = arguments
            .iter()
            .skip(1)
            .all(|argument| argument.name.is_some());
        let found = if named_after_first {
            let mut fix = String::new();
            for argument in &arguments {
                fix.push(' ');
                if let Some(name) = &argument.name {
                    fix.push_str(&name.text);
                    fix.push('=');
                }
                fix.push_str(self.given_span(argument).of(self.source));
            }
            found.fix(fix)
        } else {
            found.hint(
                "a call takes one argument without its name, first, and the others as NAME=VALUE",
            )
        };
        self.stop(found)
    }

    fn given_span(&self, argument: &crate::tree::Argument) -> Span {
        match &argument.value {
            crate::tree::Given::Value(value) => value.span,
            crate::tree::Given::Function { name, value } => name.span.to(value.span),
        }
    }
}

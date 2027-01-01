//! The names of a value (RFC 0017, "The language: values" and "functions").

use super::arguments::{Slot, Taker, Written, kind, signature};
use super::only::Of;
use super::{Called, Finder, Local, Lookup, Unit, listed};
use crate::about::{About, Spot};
use crate::elsewhere::{Here, here};
use crate::finding::{Code, Found};
use crate::functions::{FUNCTIONS, KindSet, LONGEST_NAME, PI, function_named};
use crate::host::{Mounted, nearest_within};
use crate::pack::{Answer, Kinds};
use crate::parse::{NEVER, computed_key};
use crate::pattern::Pattern;
use crate::span::Span;
use crate::token::{self, is_word};
use crate::tree::{
    Argument, Body, Compare, Given, Key, Name, Place, Quantity, TextPart, Value, ValueKind,
};
use crate::value::Kind;

/// The hint where the name of a function stands as a value.
const NO_VALUE: &str = "a function is no value: where a function of the language takes one, it is written there, as `by=x => VALUE`";

/// Where a pattern stands, and the name of one.
const PATTERN_STANDS: &str = "it stands on the right of `matches`, and as an argument of `re.find`, `re.all`, `re.places` and `re.replace`";

/// The most bytes of a written value that a finding shows as it is written.
const SHOWN: usize = 40;

/// Whether a value stands in the text as it is.
const fn is_literal(value: &Value) -> bool {
    match &value.kind {
        ValueKind::Negative(inside) => matches!(
            inside.kind,
            ValueKind::Int(_) | ValueKind::Num(_) | ValueKind::Duration(..)
        ),
        ValueKind::Bool(_)
        | ValueKind::Int(_)
        | ValueKind::Num(_)
        | ValueKind::Duration(..)
        | ValueKind::Bytes(_)
        | ValueKind::Text { .. } => true,
        _ => false,
    }
}

/// Where a value stands, as far as what is said of it depends on that.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Stands {
    /// Directly after the `in` of a `for` among the steps, where a fact that gives its
    /// elements one at a time may be.
    after_in: bool,
    /// Beside a comparison.
    compared: bool,
    /// In the `where` of this `first`, however deep.
    first: Option<Span>,
}

impl Stands {
    pub(super) const AFTER_IN: Self = Self {
        after_in: true,
        compared: false,
        first: None,
    };
}

/// What takes a value with a `??` that has no round brackets of its own.
#[derive(Clone, Copy, Debug)]
struct Beside {
    /// A comparison stands beside it.
    compared: bool,
    /// The `first` whose `where` ends with it.
    first: Option<Span>,
}

impl<'a> Finder<'a> {
    pub(super) fn value(&mut self, value: &'a Value) {
        self.value_at(value, Stands::default());
    }

    /// Reads a value that stands in a place of which more is known.
    pub(super) fn value_at(&mut self, value: &'a Value, stands: Stands) {
        if self.full() {
            return;
        }
        // What stands in the value is in the same `first`, and is no more beside what the
        // value is beside.
        let inside = Stands {
            first: stands.first,
            ..Stands::default()
        };
        match &value.kind {
            ValueKind::None
            | ValueKind::Bool(_)
            | ValueKind::Int(_)
            | ValueKind::Num(_)
            | ValueKind::Duration(..)
            | ValueKind::Bytes(_)
            | ValueKind::Text { double: false, .. } => {}
            ValueKind::Text { text, double: true } => self.plain_braces(text, value.span),
            ValueKind::TextWith(parts) => {
                for inside in parts.iter().filter_map(TextPart::value) {
                    self.value(inside);
                }
            }
            ValueKind::Pattern(_) => {
                let message = format!("a pattern is no value: {PATTERN_STANDS}");
                let hint = "`let NAME = re\"…\"` among the items of the file gives a pattern a name, which stands where the pattern may";
                self.report(Found::syntax(value.span, message).hint(hint));
            }
            ValueKind::Name(name) => self.name(name, stands.after_in),
            ValueKind::Call { name, arguments } => {
                self.call(name, arguments, value.span, stands.after_in)
            }
            ValueKind::List(values) | ValueKind::And(values) | ValueKind::Or(values) => {
                for value in values {
                    self.value_at(value, inside);
                }
            }
            ValueKind::Default(values) => {
                let whole = value.span;
                // Round brackets that are written belong to the span of what they hold.
                let open = values.last().is_none_or(|last| last.span.end == whole.end);
                let beside = Beside {
                    compared: stands.compared && open,
                    first: stands.first.filter(|first| open && first.end == whole.end),
                };
                for (at, value) in values.iter().enumerate() {
                    self.value_at(value, inside);
                    if let Some(after) = values.get(at + 1) {
                        self.never_none(value, after, beside);
                    }
                }
            }
            ValueKind::Build(build) => {
                // The list and the number of `take` are computed once, before any element.
                self.value(&build.list);
                if let Some(take) = &build.take {
                    self.value(take);
                }
                self.open_with(&build.name, Local::Element);
                if let Some(filter) = &build.filter {
                    self.value(filter);
                }
                if let Some(key) = &build.key {
                    self.value(key);
                }
                self.value(&build.value);
                self.close();
            }
            ValueKind::Record(fields) => {
                for field in fields {
                    match &field.key {
                        Key::Computed(key) => self.value(key),
                        // Only what an example is given has such a key. Here the record is a
                        // value of its own.
                        Key::Use(call) => {
                            self.report(computed_key(call.span, self.source));
                            self.value(call);
                        }
                        Key::Word(_) | Key::Text(_) => {}
                    }
                    self.value(&field.value);
                }
            }
            // Where an example is given something, `given` reads it.
            ValueKind::Fails(failure) => {
                self.report(super::cannot_fail(value.span, super::PART));
                self.value(failure);
            }
            ValueKind::Search(search) => {
                self.value_at(&search.list, inside);
                self.open_with(&search.name, Local::Element);
                if let Some(filter) = &search.filter {
                    // What stands in the `where` of another quantity gives no element.
                    let first = match search.quantity {
                        Quantity::First => Some(value.span),
                        _ => stands.first,
                    };
                    self.value_at(filter, Stands { first, ..inside });
                }
                self.close();
            }
            ValueKind::Body(body) => self.body(body),
            ValueKind::Piece { base, places } => {
                self.value(base);
                for place in places {
                    if let Place::At(at) = place {
                        self.value(at);
                    }
                }
            }
            ValueKind::Negative(value) | ValueKind::Not { value, .. } => {
                self.value_at(value, inside)
            }
            ValueKind::Chain { first, rest } => {
                self.value_at(first, inside);
                for (_, value) in rest {
                    self.value_at(value, inside);
                }
            }
            ValueKind::Test {
                left,
                compare,
                right,
            } => {
                let beside = Stands {
                    compared: true,
                    ..inside
                };
                self.value_at(left, beside);
                // A pattern, written here or under a name, is no value of its own.
                match (&right.kind, compare) {
                    (ValueKind::Pattern(text), Compare::Matches) => self.pattern(text, right.span),
                    (ValueKind::Name(name), Compare::Matches)
                        if self.pattern_named(name).is_some() => {}
                    _ => self.value_at(right, beside),
                }
            }
            ValueKind::If { arms, otherwise } => {
                for (test, then) in arms {
                    self.value_at(test, inside);
                    self.value_at(then, inside);
                }
                self.value_at(otherwise, inside);
            }
            ValueKind::Match(of) => {
                self.value_at(&of.of, inside);
                self.cases(of);
                for part in &of.parts {
                    self.value_at(&part.then, inside);
                }
            }
        }
    }

    /// A pattern where it is used. It is read here, so that what is no pattern, and a
    /// pattern that is too large, is told when the file is read.
    pub(super) fn pattern(&mut self, text: &str, span: Span) {
        let Err(error) = Pattern::new(text) else {
            return;
        };
        // The pattern stands after `re` and its quote, as it is written.
        let last = span.end as usize - 1;
        let from = (span.start as usize + 3 + error.at).min(last);
        let message = format!("this is no pattern: {}", error.message);
        let found = Found::syntax(Span::new(from, last.max(from + 1)), message);
        self.report(match error.hint {
            Some(hint) => found.hint(hint),
            None => found,
        });
    }

    /// The pattern that a name stands for: one of a `let` of the file, or of a file that
    /// it uses. A name of the steps or of the value comes first, as for every name.
    pub(super) fn pattern_named(&self, name: &Name) -> Option<&'a str> {
        let words: Vec<&str> = name.words.iter().map(|word| &*word.text).collect();
        match (self.lookup(&words), words.as_slice()) {
            (Lookup::Pattern(pattern), [_]) => Some(pattern),
            (Lookup::Used, [file, given]) => {
                let pattern = self.given_by(file)?.patterns.get(*given)?;
                Some(pattern)
            }
            _ => None,
        }
    }

    /// A value with the names that a `let` at its head gives.
    pub(super) fn body(&mut self, body: &'a Body) {
        self.open();
        for (name, value) in &body.lets {
            self.value(value);
            self.declare(name, Local::Element);
        }
        self.value(&body.value);
        self.close();
    }

    /// A text in double quotes that holds the name of something in braces.
    fn plain_braces(&mut self, text: &str, span: Span) {
        let mut names = 0;
        let mut first = None;
        let mut rest = text;
        while let Some(open) = rest.find('{') {
            rest = &rest[open + 1..];
            let Some(close) = rest.find('}') else { break };
            let inside = &rest[..close];
            let words: Vec<&str> = inside.split('.').collect();
            let is_name = words.iter().all(|word| is_word(word)) && !NEVER.contains(&words[0]);
            if is_name && !matches!(self.lookup(&words), Lookup::Nothing | Lookup::NotMounted(_)) {
                names += 1;
                first.get_or_insert(inside);
            }
            rest = &rest[close + 1..];
        }
        let Some(first) = first else { return };
        let message = format!(
            "this text holds `{{{first}}}` as it is written: only a text with `f` before it reads a value in braces"
        );
        let mut found = Found::warning(Code::PlainBraces, span, message);
        // The fix is the `f` alone where every brace of the text is such a name.
        let written = span.of(self.source);
        let braces = text.matches(['{', '}']).count();
        found = if braces == names * 2 && !written.contains("\\u{") {
            found.fix(format!("f{written}"))
        } else {
            found.hint("write `f` before the text, and `{{` and `}}` for the braces that are meant as they are")
        };
        self.report(found);
    }

    /// `??` after what always has a value: a value that is written, a parameter whose
    /// type does not take `none`, and a fact of the place.
    fn never_none(&mut self, value: &'a Value, after: &'a Value, beside: Beside) {
        let name = match &value.kind {
            ValueKind::Name(name) => name,
            _ if is_literal(value) => {
                let written = value.span.of(self.source);
                let shown = if written.len() <= SHOWN && !written.contains(['\n', '`']) {
                    format!("`{written}`")
                } else {
                    "a value that is written".to_owned()
                };
                let hint = "`??` stands after what may be `none`, or may not be there";
                return self.never_taken(value, after, beside, &shown, hint);
            }
            _ => return,
        };
        if let [word] = &*name.words
            && let Some(Local::Param { always }) = self.local(&word.text)
        {
            if always {
                let shown = format!("`{}`", word.text);
                let hint = format!(
                    "a parameter that may be `none` has it after its `=`, as `{}: TYPE = none`",
                    word.text
                );
                self.never_taken(value, after, beside, &shown, &hint);
            }
            return;
        }
        let words: Vec<&str> = name.words.iter().map(|word| &*word.text).collect();
        let Lookup::Fact {
            fact,
            name: fact_name,
            words: count,
        } = self.lookup(&words)
        else {
            return;
        };
        if count != words.len()
            || fact.params.is_some()
            || fact.stream
            || fact.kind.kinds.has(Kinds::NULL)
        {
            return;
        }
        let shown = format!("the fact `{fact_name}`");
        let hint = "`or` takes the value after it when the one before it does not hold, as an empty text does not";
        // Beside a comparison `or` would take the comparison before it.
        if beside.compared || beside.first.is_some() {
            return self.never_taken(value, after, beside, &shown, hint);
        }
        let Some(mark) = token::mark_between(self.source, value.span, after.span, "??") else {
            return;
        };
        let message = never_taken(&shown);
        self.report(
            Found::warning(Code::NeverNone, mark, message)
                .hint(hint)
                .fix("or"),
        );
    }

    /// The warning on a `??` between two values, of which the first, `shown`, always has
    /// a value. `x > 0 ?? 1` is `x > (0 ?? 1)`, so beside a comparison the brackets are
    /// what is missing, and in the `where` of a `first` they belong round the `first`.
    fn never_taken(
        &mut self,
        value: &Value,
        after: &Value,
        beside: Beside,
        shown: &str,
        hint: &str,
    ) {
        let message = never_taken(shown);
        // Where the `first` ends with this value, its brackets end before the `??`.
        if let Some(first) = beside.first {
            let until = Span::new(first.start as usize, value.span.end as usize);
            let rest = Span::new(value.span.end as usize, first.end as usize);
            let fix = format!("({}){}", until.of(self.source), rest.of(self.source));
            let hint = "`??` belongs to what stands right before it. With round brackets round the `first`, the value after `??` is taken where no element fits";
            self.report(
                Found::warning(Code::NeverNone, first, message)
                    .hint(hint)
                    .fix(fix),
            );
            return;
        }
        let Some(mark) = token::mark_between(self.source, value.span, after.span, "??") else {
            return;
        };
        let hint = if beside.compared {
            "`??` is read before a comparison, so `a > 0 ?? 1` is `a > (0 ?? 1)`: round brackets go round what may be `none` and its `??`"
        } else {
            hint
        };
        self.report(Found::warning(Code::NeverNone, mark, message).hint(hint));
    }

    fn name(&mut self, name: &'a Name, after_in: bool) {
        let words: Vec<&str> = name.words.iter().map(|word| &*word.text).collect();
        let found = self.lookup(&words);
        if let Lookup::Local(slot) = found {
            self.shadows.read(&name.words[0].text, slot);
        }
        let what = match &found {
            Lookup::Keep => Some("a kept value"),
            Lookup::Let(_) | Lookup::Pattern(_) => Some("a `let` of the file"),
            Lookup::Used => Some("a name of another file"),
            Lookup::Fact { .. } => Some("a fact"),
            _ => None,
        };
        if let Some(what) = what
            && !self.written_out(name.span(), &name.text(), what)
        {
            return;
        }
        match found {
            Lookup::Local(_) | Lookup::EventName | Lookup::Failed | Lookup::Pi => {}
            Lookup::Event => self.event_field(name),
            // A kept value is of the run that reads it.
            Lookup::Keep => self.binds(|| format!("the kept value `{}`", words[0])),
            Lookup::Used => self.used_name(name, &words),
            Lookup::Let(target) => self.reach(Unit::Let(target)),
            Lookup::Pattern(_) => self.pattern_as_value(name.words[0].span, words[0]),
            Lookup::Fact {
                fact,
                name: fact_name,
                words: count,
            } => {
                if fact.of_run {
                    self.binds(|| format!("the fact `{fact_name}`"));
                }
                self.touches(&fact_name, false, name.span());
                if let Some(params) = &fact.params
                    && fact.needs_arguments()
                {
                    let slots = Slot::of_schema(params);
                    let written = signature(&fact_name, &slots);
                    let message =
                        format!("the fact `{fact_name}` is asked with its arguments: `{written}`");
                    self.report(Found::error(Code::BadArguments, name.span(), message));
                } else if fact.stream {
                    let is_whole = count == words.len();
                    self.stream(&fact_name, name.span(), after_in && is_whole);
                }
            }
            Lookup::NotMounted(head) => {
                let message = format!("the place `{}` does not mount `{head}`", self.place());
                self.not_mounted(&head, name.span(), message);
            }
            Lookup::Nothing => self.no_name(name, &words),
        }
    }

    /// A fact that gives its elements one at a time stands only after the `in` of a
    /// `for` among the steps of an action or of a rule, at level 3.
    pub(super) fn stream(&mut self, name: &str, span: Span, after_in: bool) {
        let (message, hint) = if self.level < 3 {
            (
                format!(
                    "`{name}` gives its elements one at a time, to a `for` at level 3, and the place `{}` is of level {}",
                    self.place(),
                    self.level
                ),
                "a fact that is a list is read whole, and a `for` goes through it".to_owned(),
            )
        } else if self.in_function {
            (
                format!("`{name}` gives its elements one at a time, and a function waits for nothing"),
                "a function only computes: the `for` that takes each element as it comes is written in an action".to_owned(),
            )
        } else if self.in_defer {
            (
                format!(
                    "`{name}` gives its elements one at a time, and what is put off waits for nothing but its calls"
                ),
                "the `for` that takes each element stands outside the `defer`".to_owned(),
            )
        } else if after_in {
            self.holds("a `for` over a stream");
            return;
        } else {
            (
                format!(
                    "`{name}` gives its elements one at a time, and stands only after the `in` of a `for` among the steps of an action or of a rule"
                ),
                format!(
                    "`for x in {name} {{ }}` takes each element as it comes; a call for each element goes through a list"
                ),
            )
        };
        self.report(Found::error(Code::NotHere, span, message).hint(hint));
    }

    /// Whether a function has this name: of the file, of a file that it uses, or of the
    /// language.
    pub(super) fn is_function(&self, name: &str) -> bool {
        self.functions.contains_key(name)
            || self.declared.contains(name)
            || function_named(name).is_some()
    }

    /// Whether a name is that of a function: of the language, of the file, or of a file
    /// that is used, as `lib.rank`. An own function of a used file is none here.
    pub(super) fn names_function(&self, name: &Name) -> bool {
        let text = name.text();
        self.is_function(&text)
            || text.split_once('.').is_some_and(|(file, given)| {
                self.given_by(file).is_some_and(|exports| {
                    exports.functions.contains_key(given) || exports.records.contains_key(given)
                })
            })
    }

    /// A field of `event` that no event of the rule has by its pack. It is a warning:
    /// a source may send more than its pack says, and nothing holds it to that. One
    /// event that has the field, or that says no fields, is enough to say nothing.
    fn event_field(&mut self, name: &'a Name) {
        let (Some(field), Some(rule), host) = (name.words.get(1), self.rule, self.host) else {
            return;
        };
        let mut known: Vec<&str> = Vec::new();
        for trigger in &rule.triggers {
            let Mounted::Here(event) = host.event(&trigger.name.text()) else {
                return;
            };
            if !event.fields.closed || event.fields.property(&field.text).is_some() {
                return;
            }
            known.extend(event.fields.properties());
        }
        let near = nearest_within(&field.text, known.iter().copied(), &mut self.near);
        let message = format!("{} not have the field `{}`", self.heard(), field.text);
        let hint = "a rule fails where it reads a field that is not there, and a `when` then does not hold";
        // Of several events no one alone has it not.
        let about = match rule.triggers.as_slice() {
            [one] => About::named_in(&field.text, &one.name.text()),
            _ => About::named(&field.text),
        };
        self.report(
            Found::warning(Code::EventField, field.span, message)
                .hint(hint)
                .nearest(near)
                .about(about),
        );
    }

    /// A name that is none of what a value may name.
    fn no_name(&mut self, name: &'a Name, words: &[&str]) {
        let text = name.text();
        let span = name.span();
        if let Some(ours) = written_otherwise(&text) {
            let message = format!("`{text}` is written `{ours}`");
            // It may stand behind a `/`.
            let fix = match ours.contains(' ') {
                true => format!("({ours})"),
                false => ours.to_owned(),
            };
            self.report(Found::error(Code::NoFact, span, message).fix(fix));
            return;
        }
        if self.is_action(&text) {
            let message =
                format!("`{text}` is an action: it is a step of its own, and stands in no value");
            let hint = format!("`{text} … as NAME` in a step names what it gave");
            self.report(Found::error(Code::NoFact, span, message).hint(hint));
            return;
        }
        if self.is_function(&text) {
            let message =
                format!("`{text}` is a function, and stands with its arguments: `{text}(…)`");
            self.report(Found::error(Code::NoFact, span, message).hint(NO_VALUE));
            return;
        }
        if self.answers.iter().any(|answer| answer.name == text) {
            let message =
                format!("`{text}` is an answer, and is written as a function is: `{text}()`");
            self.report(Found::error(Code::NoFact, span, message).fix(format!("{text}()")));
            return;
        }
        if self.failed && is_an_error(words[0]) {
            self.no_error(name, words);
            return;
        }
        let there = match words[0] {
            "event" => Some("`event` is there in a rule, and this is none"),
            "event_name" => Some("`event_name` is there in a rule, and this is none"),
            "failed" => Some("`failed` is there in the block after `else`, and this is none"),
            _ => None,
        };
        if let Some(message) = there {
            self.report(Found::error(Code::NoFact, span, message));
            return;
        }
        let host = self.host;
        let locals = self.locals().map(|(name, _)| name);
        let of_file = self.lets.iter().chain(&self.keeps).copied();
        let of_file = of_file.chain(self.patterns.keys().copied());
        // A family among the facts stands for its names: `var.file` for `vars.file`.
        let facts = host.facts().map(|fact| fact.name.as_str());
        let known = locals.chain(of_file).chain(facts).chain([PI.0]);
        let known: Vec<&str> = known.collect();
        let mut near = nearest_within(&text, known.iter().copied(), &mut self.near);
        if near.is_empty() && words.len() > 1 {
            // The first word may be the name, and the others fields of its value.
            near = nearest_within(words[0], known.iter().copied(), &mut self.near);
        }
        let message = format!(
            "nothing is named `{text}`: no name of these lines, none of the file, and no fact of the place `{}`",
            self.place()
        );
        self.report(Found::error(Code::NoFact, span, message).nearest(near));
    }

    /// The name by which another language has the error in the block that takes it:
    /// `failed` is meant. Its fix writes that where a field of a failure follows. What the
    /// name alone would be, a text or a record, is for the writer to say.
    fn no_error(&mut self, name: &Name, words: &[&str]) {
        let found = |span| {
            let message = format!(
                "nothing is named `{}`: what failed is `failed` in the block after `else`",
                words[0]
            );
            Found::error(Code::NoFact, span, message)
        };
        let found = match words.get(1) {
            Some(&("code" | "message" | "result" | "final")) => {
                found(name.words[0].span).fix("failed")
            }
            _ => found(name.span()).hint(
                "`failed.message` is what is said of it, and `failed.code` its kind; `failed.result` is what the step had by then, and `failed.final` whether it would fail again",
            ),
        };
        self.report(found);
    }

    /// A name with brackets after it: a function of the file or of the language, a
    /// fact with arguments, or an answer of the rule's events.
    fn call(&mut self, name: &'a Name, arguments: &'a [Argument], span: Span, after_in: bool) {
        let text = name.text();
        let called = self.called(name);
        // The value of a `keep` uses the functions of the language, and no others.
        let is = match called {
            Called::OfFile(_) => Some("a function of the file"),
            Called::Declared => Some("a record of the file"),
            Called::OfUsed => Some("a function of another file"),
            Called::Fact(_) | Called::PlainFact(_) => Some("a fact"),
            _ => None,
        };
        if let Some(is) = is
            && !self.written_out(name.span(), &text, is)
        {
            self.unchecked(arguments);
            return;
        }
        match called {
            Called::OfFile(function) => {
                self.reach(Unit::Function(&function.name.text));
                let (records, used) = (self.records, self.used);
                let callee = self.callee(kind::FUNCTION, function, || {
                    let params = function.params.iter();
                    let slot = |param| Slot::of_param(param, false, records, used);
                    params.map(slot).collect()
                });
                self.in_order(&text, &callee, arguments, span);
            }
            Called::Declared => self.read_by(&text, arguments, span),
            Called::OfUsed => self.used_function(name, arguments, span),
            Called::OfLanguage(function) => {
                if self.values_for_one_list(function, arguments) {
                    return;
                }
                let callee = self.callee(kind::OF_LANGUAGE, function, || {
                    function.params.iter().map(Slot::of_function).collect()
                });
                self.in_order(&text, &callee, arguments, span);
            }
            Called::Fact(fact) | Called::PlainFact(fact) => {
                if fact.of_run {
                    self.binds(|| format!("the fact `{text}`"));
                }
                self.touches(&text, false, name.span());
                match &fact.params {
                    Some(params) => {
                        self.hides(
                            &text,
                            "a fact",
                            &[self.host.pack_of_fact(&text)],
                            name.span(),
                        );
                        let callee = self.callee(kind::OF_PACK, params, || Slot::of_schema(params));
                        self.in_order(&text, &callee, arguments, span);
                    }
                    None => {
                        let brackets = Span {
                            start: name.span().end,
                            end: span.end,
                        };
                        let message = format!(
                            "the fact `{text}` takes no arguments, and is read by its name alone"
                        );
                        let mut found = Found::error(Code::BadArguments, brackets, message);
                        if arguments.is_empty() {
                            found = found.fix("");
                        }
                        self.report(found);
                        self.unchecked(arguments);
                    }
                }
                if fact.stream {
                    self.stream(&text, name.span(), after_in);
                }
            }
            Called::NotMounted => {
                let message = format!("the place `{}` does not mount `{text}`", self.place());
                self.not_mounted(&text, name.span(), message);
                self.unchecked(arguments);
            }
            Called::Answer(answer) => {
                self.hides(&text, "an answer", &self.givers(), name.span());
                self.answered(answer, name, &text, arguments);
            }
            Called::Nothing => {
                self.no_function(name, &text, arguments, span);
            }
        }
    }

    /// The packs of the events that the rule of the answers hears, each of them once.
    fn givers(&self) -> Vec<Option<&'a str>> {
        let host = self.host;
        let triggers = self.answering.iter().flat_map(|rule| &rule.triggers);
        let mut packs: Vec<Option<&'a str>> = Vec::new();
        for pack in triggers.map(|trigger| host.pack_of_event(&trigger.name.text())) {
            if !packs.contains(&pack) {
                packs.push(pack);
            }
        }
        packs
    }

    /// A name of the place that hides a function of the language does not show in the
    /// file, so the file is told at each use of it.
    fn hides(&mut self, text: &str, what: &str, packs: &[Option<&str>], span: Span) {
        if function_named(text).is_none() {
            return;
        }
        let packs: Vec<String> = packs
            .iter()
            .flatten()
            .map(|pack| format!("`{pack}`"))
            .collect();
        let by = match packs.as_slice() {
            [one] => format!("the pack {one}"),
            _ => format!("the packs {}", listed(&packs, "and")),
        };
        let message = format!(
            "`{text}` is {what} of the place `{}` here, and hides the function `{text}` of the language",
            self.place()
        );
        let give = if packs.len() == 1 { "gives" } else { "give" };
        let hint = format!(
            "{by} {give} the name `{text}`, and what a place gives comes before the language: at this place no file reaches the function"
        );
        self.report(Found::warning(Code::HidesFunction, span, message).hint(hint));
    }

    /// The use of an answer, against what it takes.
    fn answered(
        &mut self,
        answer: &'a Answer,
        name: &'a Name,
        text: &str,
        arguments: &'a [Argument],
    ) {
        let params = &answer.params;
        let callee = self.callee(kind::OF_PACK, params, || Slot::of_schema(params));
        let mut values = Vec::new();
        let mut named = Vec::new();
        for argument in arguments {
            match (&argument.name, &argument.value) {
                (None, Given::Value(value)) => values.push(value),
                (Some(name), Given::Value(value)) => named.push((name, value)),
                (_, Given::Function { .. }) => self.unchecked(std::slice::from_ref(argument)),
            }
        }
        let (main, others) = match values.split_first() {
            Some((main, others)) => (Some(*main), others),
            None => (None, &[][..]),
        };
        let taker = Taker {
            what: Spot::Said {
                words: &format!("the answer `{text}`"),
                name: text,
            },
            name: text,
            callee: &callee,
            closed: answer.params.closed,
            main: answer.main.as_deref(),
            of_file: false,
        };
        self.by_name(
            &taker,
            &Written {
                main,
                unnamed: others,
                named: &named,
                at: name.span(),
                step: false,
            },
        );
    }

    /// The name of a pattern where a value stands.
    fn pattern_as_value(&mut self, span: Span, name: &str) {
        let message =
            format!("`{name}` names a pattern, and a pattern is no value: {PATTERN_STANDS}");
        self.report(Found::syntax(span, message));
    }

    /// A name that a used file gives: `ver.limit`. The words after it are fields.
    fn used_name(&mut self, name: &'a Name, words: &[&str]) {
        // A file that was not read is not checked here.
        let (Some(exports), Some(&given)) = (self.given_by(words[0]), words.get(1)) else {
            return;
        };
        if exports.lets.contains(given) {
            let span = name.words[0].span.to(name.words[1].span);
            self.takes(words[0], Of::Let, given, span);
            if let Some(what) = exports.of_run.values.get(given) {
                self.binds_by(what, format!("{}.{given}", words[0]));
            }
            return;
        }
        let file = words[0];
        let span = name.words[0].span.to(name.words[1].span);
        if exports.patterns.contains_key(given) {
            self.pattern_as_value(span, &format!("{file}.{given}"));
            return;
        }
        let found = if given.starts_with('_') {
            let message = format!(
                "`{given}` is the own name of the file that `{file}` names, and is not taken from it"
            );
            Found::error(Code::NoFact, span, message)
        } else if exports.functions.contains_key(given) {
            let message = format!(
                "`{file}.{given}` is a function, and stands with its arguments: `{file}.{given}(…)`"
            );
            Found::error(Code::NoFact, span, message).hint(NO_VALUE)
        } else {
            let known: Vec<String> = exports
                .lets
                .iter()
                .chain(exports.patterns.keys())
                .map(|name| format!("{file}.{name}"))
                .collect();
            let wanted = format!("{file}.{given}");
            let near = nearest_within(&wanted, known.iter().map(String::as_str), &mut self.near);
            let message = format!("the file that `{file}` names gives no `{given}`");
            let of_place = matches!(self.host.fact(&wanted), Mounted::Here(_));
            let mut found = Found::error(Code::NoFact, span, message).nearest(near);
            if of_place && let Some(hint) = self.hidden_by_use(file, &wanted, true) {
                found = found.hint(hint);
            }
            found
        };
        self.report(found);
    }

    /// A function that a used file gives: `ver.parse(tag)`.
    fn used_function(&mut self, name: &'a Name, arguments: &'a [Argument], span: Span) {
        let file = &*name.words[0].text;
        let Some(exports) = self.given_by(file) else {
            // A file that was not read is not checked here.
            self.unchecked(arguments);
            return;
        };
        let given = name.words[1..]
            .iter()
            .map(|word| &*word.text)
            .collect::<Vec<_>>()
            .join(".");
        if exports.records.contains_key(&given) {
            self.read_by(&name.text(), arguments, span);
            return;
        }
        if let Some(heads) = exports.functions.get(&given) {
            self.takes(file, Of::Function, &given, name.span());
            if let Some(what) = exports.of_run.values.get(&given) {
                self.binds_by(what, name.text().into_owned());
            }
            let callee = self.callee(kind::OF_USED, heads, || {
                heads.iter().map(Slot::of_head).collect()
            });
            self.in_order(&name.text(), &callee, arguments, span);
            return;
        }
        // `folder.split("/")`, where a name of the steps is that of a used file as well.
        if self.local(file).is_some() && function_named(&given).is_some() {
            self.no_function(name, &name.text(), arguments, span);
            return;
        }
        let found = if given.starts_with('_') {
            let message = format!(
                "`{given}` is the own function of the file that `{file}` names, and is not taken from it"
            );
            Found::error(Code::NoFunction, name.span(), message)
        } else if exports.actions.contains_key(&given) {
            let message = format!(
                "`{file}.{given}` is an action: it is a step of its own, and stands in no value"
            );
            Found::error(Code::NoFunction, name.span(), message)
        } else {
            let known: Vec<String> = exports
                .functions
                .keys()
                .chain(exports.records.keys())
                .map(|name| format!("{file}.{name}"))
                .collect();
            let known = known.iter().map(String::as_str);
            let whole = name.text();
            let near = nearest_within(&whole, known, &mut self.near);
            let message = format!("the file that `{file}` names gives no function `{given}`");
            let fact = self.host.fact(&whole);
            let of_place = matches!(fact, Mounted::Here(fact) if fact.params.is_some());
            let mut found = Found::error(Code::NoFunction, name.span(), message).nearest(near);
            if let Some(hint) = self.hidden_by_use(file, &whole, of_place) {
                found = found.hint(hint);
            }
            found
        };
        self.report(found.about(About::named_in(&given, file)));
    }

    /// `NAME(x)` of a declared record: one value, without a name. Other languages make a
    /// record by the names of its fields.
    fn read_by(&mut self, text: &str, arguments: &'a [Argument], span: Span) {
        self.unchecked(arguments);
        if let [Argument { name: None, .. }] = arguments {
            return;
        }
        let about = About::within_alone(text);
        if arguments.is_empty() {
            let message = format!("`{text}` needs the value that it reads");
            self.report(Found::error(Code::BadArguments, span, message).about(about));
            return;
        }
        let message = format!("`{text}` reads one value, which is written without a name");
        let mut found = Found::error(Code::BadArguments, span, message).about(about);
        let fields: Option<Vec<String>> = arguments
            .iter()
            .map(|argument| match (&argument.name, &argument.value) {
                (Some(name), Given::Value(value)) => {
                    Some(format!("{}: {}", name.text, value.span.of(self.source)))
                }
                _ => None,
            })
            .collect();
        if let Some(fields) = fields {
            found = found.fix(format!("{text}({{{}}})", fields.join(", ")));
        }
        self.report(found);
    }

    /// The names in arguments whose parameters are not known here.
    pub(super) fn unchecked(&mut self, arguments: &'a [Argument]) {
        self.unchecked_of(arguments, false);
    }

    /// The same, where a function among them is what other languages give there.
    fn unchecked_of(&mut self, arguments: &'a [Argument], takes_function: bool) {
        for argument in arguments {
            match &argument.value {
                Given::Value(value) => self.value(value),
                Given::Function { name, value } => {
                    if !takes_function {
                        self.function_given(name.span.to(value.span), None);
                    }
                    self.open_with(name, Local::Element);
                    self.value(value);
                    self.close();
                }
            }
        }
    }

    /// `NAME => VALUE` where no function is taken.
    pub(super) fn function_given(&mut self, span: Span, of: Option<&str>) {
        let message = match of {
            Some(of) => format!(
                "{of} takes a value, and this is a function that is written where it is given"
            ),
            None => {
                "`NAME => VALUE` stands only where a function of the language takes one".to_owned()
            }
        };
        let hint = "the functions that take one name it `by` or `new`, as in `sort(list, by=x => VALUE)`; a list is made from another with `[VALUE for x in LIST]`";
        self.report(Found::syntax(span, message).hint(hint));
    }

    /// A name with brackets that is no function.
    fn no_function(&mut self, name: &'a Name, text: &str, arguments: &'a [Argument], span: Span) {
        let words: Vec<&str> = name.words.iter().map(|word| &*word.text).collect();
        let elsewhere = self.known_elsewhere(&words, text);
        let takes_function = elsewhere
            .as_ref()
            .is_some_and(|(here, _)| here.takes_function());
        self.unchecked_of(arguments, takes_function);
        if text == PI.0 {
            let message = "`math.pi` is a value, and stands without brackets";
            let found = Found::error(Code::NoFunction, span, message);
            self.report(match arguments {
                [] => found.fix(PI.0),
                _ => found,
            });
            return;
        }
        // A function after a value and a dot: `folder.split("/")`. The name of a function
        // has few words, so only the last ones can be one.
        let from = words.len().saturating_sub(LONGEST_NAME).max(1);
        for count in from..words.len() {
            let function = words[count..].join(".");
            let is_function = function_named(&function).is_some()
                || self.functions.contains_key(function.as_str());
            if !is_function
                || matches!(
                    self.lookup(&words[..count]),
                    Lookup::Nothing | Lookup::NotMounted(_)
                )
            {
                continue;
            }
            let value = words[..count].join(".");
            let inside = self
                .source
                .get(name.span().end as usize + 1..(span.end as usize).saturating_sub(1));
            let written = match inside.map(str::trim) {
                Some(inside) if !inside.is_empty() => format!("{function}({value}, {inside})"),
                _ => format!("{function}({value})"),
            };
            let message = format!(
                "`{function}` is a function, and takes `{value}` as its first argument: it does not stand after a dot"
            );
            self.report(
                Found::error(Code::NoFunction, span, message)
                    .hint(format!("`{written}`"))
                    .about(About::named(&function)),
            );
            return;
        }
        if self.is_action(text) {
            let message =
                format!("`{text}` is an action: it is a step of its own, and stands in no value");
            let hint = format!("`{text} … as NAME` in a step names what it gave");
            self.report(Found::error(Code::NoFunction, name.span(), message).hint(hint));
            return;
        }
        let host = self.host;
        let takes = host
            .events()
            .find(|event| event.answers.iter().any(|answer| answer.name == text));
        if self.rule.is_some() && takes.is_some() {
            self.bad_answer(text, name.span());
            return;
        }
        if let Some(event) = takes {
            let message = format!(
                "`{text}` is an answer, and stands in a rule on the event `{}`",
                event.name
            );
            self.report(Found::error(Code::NoFunction, name.span(), message));
            return;
        }
        // The words that search a list are no functions, and are easily written as one.
        let search = match text {
            "count" => Some(
                "`len(LIST)` gives how many elements a list has, and `count x in LIST where CONDITION` for how many of them a condition holds",
            ),
            "first" => Some(
                "`LIST[0]` is the first element of a list, and `first x in LIST where CONDITION` the first for which a condition holds",
            ),
            "any" | "all" => Some(
                "a search of a list has no brackets: `any x in LIST where CONDITION`, and `all` likewise",
            ),
            _ => None,
        };
        if let Some(hint) = search {
            let message = format!("`{text}` begins a search of a list, and is no function");
            self.report(Found::error(Code::NoFunction, name.span(), message).hint(hint));
            return;
        }
        if let Some((here, before)) = elsewhere {
            let found = |message| Found::error(Code::NoFunction, name.span(), message);
            self.report(match (here, before) {
                (Here::Written { same: true, .. }, None) => {
                    match here.written(self.source, arguments) {
                        Some(ours) => {
                            let message = format!("`{text}(…)` is written `{ours}`");
                            Found::error(Code::NoFunction, span, message).fix(ours)
                        }
                        None => found(format!("no function is named `{text}`")).hint(here.hint(
                            self.source,
                            None,
                            arguments,
                        )),
                    }
                }
                (Here::Function { name: ours, .. }, None) => {
                    let found = found(format!("`{text}` is written `{ours}`"));
                    match here.renamed(arguments) {
                        Some(ours) => found.fix(ours),
                        None => found.hint(here.hint(self.source, None, arguments)),
                    }
                }
                (_, before) => found(format!("no function is named `{text}`")).hint(here.hint(
                    self.source,
                    before.as_deref(),
                    arguments,
                )),
            });
            return;
        }
        let of_language = FUNCTIONS.iter().map(|function| function.name);
        let of_file = self.functions.keys().copied();
        let asked = host.facts().filter(|fact| fact.params.is_some());
        let facts = asked.map(|fact| fact.name.as_str());
        let answers = self.answers.iter().map(|answer| answer.name.as_str());
        let known = of_language.chain(of_file).chain(facts).chain(answers);
        let near = nearest_within(text, known, &mut self.near);
        let message = format!("no function is named `{text}`");
        self.report(Found::error(Code::NoFunction, name.span(), message).nearest(near));
    }
}

impl<'a> Finder<'a> {
    /// What a function of another language is here, and the value that it stands after:
    /// `startsWith(t, p)`, and `t.startsWith(p)` where `t` is a name that is there.
    fn known_elsewhere(&self, words: &[&str], text: &str) -> Option<(Here, Option<String>)> {
        if let Some(here) = here(text) {
            return Some((here, None));
        }
        let (last, before) = words.split_last()?;
        if before.is_empty()
            || matches!(self.lookup(before), Lookup::Nothing | Lookup::NotMounted(_))
        {
            return None;
        }
        Some((here(last)?, Some(before.join("."))))
    }
}

/// Whether other languages write this name for the error that a block takes.
fn is_an_error(word: &str) -> bool {
    matches!(word, "error" | "err" | "e" | "ex" | "exception")
}

/// The words of other languages that are read as names, and what this language has for
/// them: the finding of the name that was not found carries the fix.
fn written_otherwise(word: &str) -> Option<&'static str> {
    Some(match word {
        "null" | "nil" | "None" | "undefined" | "NULL" | "Nil" => "none",
        "True" | "TRUE" => "true",
        "False" | "FALSE" => "false",
        "Math.PI" => "math.pi",
        "math.e" | "Math.E" => "math.exp(1)",
        "math.tau" => "2 * math.pi",
        _ => return None,
    })
}

/// The kinds of a schema as [`taken`] has them. A pack's `number` and `string` take a
/// duration and a time too, and are called what they are.
pub(crate) fn kinds_taken(kinds: Kinds) -> KindSet {
    let mut said = crate::ahead::kinds_of(kinds);
    if kinds.has(Kinds::NUM) {
        said = said.without(KindSet::one(Kind::Duration));
    }
    if kinds.has(Kinds::TEXT) {
        said = said.without(KindSet::one(Kind::Time));
    }
    said
}

/// The kinds of a schema in the words of the language: `a text or none`.
pub(crate) fn taken(kinds: Kinds) -> String {
    let mut words = Vec::new();
    let mut add = |word: &str| words.push(word.to_owned());
    if kinds.has(Kinds::TEXT) {
        add("a text");
    }
    if kinds.has(Kinds::NUM) {
        add("a number");
    } else if kinds.has(Kinds::INTEGER) {
        add("an int");
    } else if kinds.meets(Kinds::FRACTION) {
        add("a num");
    }
    // A pack's `number` and `string` take these too, and are called what they are.
    if kinds.has(Kinds::DURATION) && !kinds.has(Kinds::NUM) {
        add("a duration");
    }
    if kinds.has(Kinds::TIME) && !kinds.has(Kinds::TEXT) {
        add("a time");
    }
    if kinds.has(Kinds::BYTES) {
        add("bytes");
    }
    if kinds.has(Kinds::BOOLEAN) {
        add("a bool");
    }
    if kinds.has(Kinds::ARRAY) {
        add("a list");
    }
    if kinds.has(Kinds::OBJECT) {
        add("a record");
    }
    if kinds.has(Kinds::NULL) {
        add("none");
    }
    listed(&words, "or")
}

/// What the warning `never_none` says of a value.
pub(crate) fn never_taken(shown: &str) -> String {
    format!("{shown} always has a value, so what stands after `??` is never taken")
}

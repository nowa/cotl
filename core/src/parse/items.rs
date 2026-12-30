//! The items of a file: what it uses, names, keeps and adds, its rules and its examples.

use crate::tables::HashSet;

use super::{Parser, Read, Stop, other_language};
use crate::finding::Found;
use crate::span::Span;
use crate::token::{Kind, Mark, whole};
use crate::tree::{
    Action, Example, File, Function, FunctionBody, Item, ItemKind, Mode, Modifier, ModifierKind,
    Only, Param, PlaceLine, PlaceOf, Rule, Then, Trigger, Type, Value, ValueKind, Word,
};

/// How the line of a place is written, for a hint.
const PLACE: &str =
    "`place run`, or `place serve pack \"FILE\"`: the first line of the file, and alone on it";
/// How the list after a `use` is written, for a hint.
const ONLY: &str = "`use \"lib/NAME.cotl\" as NAME only [\"file.read\", \"out.*\"]`";

impl Parser<'_> {
    /// `file = [ place ] { item }`
    pub(super) fn file(&mut self) -> File {
        let mut items: Vec<Item> = Vec::new();
        loop {
            while self.is_mark(0, Mark::Semicolon) {
                self.bump();
            }
            let token = self.peek();
            if token.kind == Kind::End {
                break;
            }
            let from = self.at;
            match self.item() {
                Ok(kind) => {
                    if matches!(kind, ItemKind::Place(_)) {
                        // The line is found by its place in the text alone, by a
                        // reader that reads no more of the file: so it begins its
                        // line, ends on it, and nothing else stands there.
                        let span = token.span.to(self.last());
                        let next = self.peek();
                        let alone = token.first
                            && !span.of(self.source).contains('\n')
                            && (next.first || next.kind == Kind::End);
                        if !items.is_empty() {
                            self.found(
                                Found::syntax(
                                    span,
                                    "`place` is the first line of a file, before its other items, and stands once",
                                )
                                .hint(PLACE),
                            );
                        } else if !alone {
                            self.found(
                                Found::syntax(
                                    span,
                                    "`place` begins its line, ends on it, and has the line to itself",
                                )
                                .hint(PLACE),
                            );
                        }
                    }
                    if let ItemKind::Use { name, .. } = &kind
                        && items.iter().any(|item| {
                            !matches!(item.kind, ItemKind::Use { .. } | ItemKind::Place(_))
                        })
                    {
                        let span = token.span.to(name.span);
                        self.found(Found::syntax(
                            span,
                            "`use` stands at the head of a file, before its other items",
                        ));
                    }
                    let comment = self.comment_above(token.line);
                    items.push(Item {
                        kind,
                        span: token.span.to(self.last()),
                        comment,
                    });
                    if !self.at_end() {
                        let token = self.peek();
                        let message = format!("{} after the end of an item", self.shown(token));
                        self.found(
                            Found::syntax(token.span, message)
                                .hint("an item ends with its line, or at `;`"),
                        );
                        self.skip(from);
                    }
                }
                Err(Stop) => self.skip(from),
            }
        }
        File { items }
    }

    /// `item = use | let | function | kept | action | rule | example`, and the line of
    /// a place, which `file` holds to the head.
    fn item(&mut self) -> Read<ItemKind> {
        let token = self.peek();
        match self.word_ahead(0) {
            Some("place") => self.place_item(),
            Some("use") => self.use_item(),
            Some("let") => {
                self.bump();
                let name = self.word("a name")?;
                self.mark(Mark::Is, "`=`")?;
                Ok(ItemKind::Let {
                    name,
                    value: self.value()?,
                })
            }
            Some("keep") => {
                self.bump();
                let name = self.word("the name of a kept value")?;
                self.mark(Mark::Is, "`=`, and the value that it has at first")?;
                Ok(ItemKind::Keep {
                    name,
                    value: self.value()?,
                })
            }
            Some("fn") => self.function(),
            // The same of another language, where a name and a bracket follow it.
            Some(word @ ("def" | "function" | "func"))
                if self.ahead(1).kind == Kind::Word && self.is_mark(2, Mark::RoundOpen) =>
            {
                self.found(Found::syntax(token.span, format!("`{word}` is `fn`")).fix("fn").hint(
                    "`fn NAME(…) = VALUE` or `fn NAME(…) { }` computes, and `action NAME(…) { }` does steps",
                ));
                self.function()
            }
            Some("action") => self.action(),
            Some("on") => self.rule(),
            Some("example") => self.example(),
            Some(word) => {
                let found = Found::syntax(
                    token.span,
                    format!("`{word}` where an item of a file was expected"),
                );
                let found = match other_language(word) {
                    Some(other) => found.hint(other),
                    None => found.hint(
                        "a file holds `use`, `let`, `fn`, `keep`, `action`, `on` and `example`; steps stand in an action, as `action main() { … }`",
                    ),
                };
                self.stop(found)
            }
            None => {
                let message = format!("{} where an item of a file was expected", self.shown(token));
                self.stop(
                    Found::syntax(token.span, message).hint(
                        "a file holds `use`, `let`, `fn`, `keep`, `action`, `on` and `example`",
                    ),
                )
            }
        }
    }

    /// `place = "place" ( word | text ) { "pack" text } [ "lines" name ]`
    fn place_item(&mut self) -> Read<ItemKind> {
        let word = self.bump();
        let token = self.peek();
        let place = match token.kind {
            _ if self.at_end() => None,
            Kind::Text(text) => Some(PlaceOf::File(self.text_at(text), token.span)),
            Kind::Word => Some(PlaceOf::Name(Word {
                text: self.text_of(token).into(),
                span: token.span,
            })),
            _ => None,
        };
        let Some(place) = place else {
            // Where the line ends after the word, the finding stands at the word.
            if self.at_end() {
                let message = "`place` names a place: by its name, or by the file of one";
                return self.stop(Found::syntax(word.span, message).hint(PLACE));
            }
            let message = format!(
                "{} where the name of a place, or the file of one, was expected",
                self.shown(token)
            );
            return self.stop(Found::syntax(token.span, message).hint(PLACE));
        };
        self.bump();
        let mut packs = Vec::new();
        while self.is_word(0, "pack") && !self.at_end() {
            let word = self.bump();
            let path = self.peek();
            if self.at_end() {
                let message = "`pack` names the file of a pack";
                return self.stop(Found::syntax(word.span, message).hint(PLACE));
            }
            let Kind::Text(text) = path.kind else {
                let message = format!("{} where the file of a pack was expected", self.shown(path));
                return self.stop(Found::syntax(path.span, message).hint(PLACE));
            };
            self.bump();
            packs.push((self.text_at(text), path.span));
        }
        let lines = if self.is_word(0, "lines") && !self.at_end() {
            self.bump();
            if self.at_end() {
                let span = self.last();
                return self.stop(
                    Found::syntax(
                        span,
                        "`lines` names the events that the lines of a source are",
                    )
                    .hint("`place serve lines NAME`"),
                );
            }
            Some(self.name("the name of the events of a source")?)
        } else {
            None
        };
        Ok(ItemKind::Place(PlaceLine {
            place,
            packs,
            lines,
        }))
    }

    /// `use = "use" text "as" word [ "only" "[" [ text { "," text } [ "," ] ] "]" ]`
    fn use_item(&mut self) -> Read<ItemKind> {
        let token = self.bump();
        let path = self.peek();
        let Kind::Text(text) = path.kind else {
            return self.stop(
                Found::syntax(
                    path.span,
                    format!("{} where the path of a file was expected", self.shown(path)),
                )
                .hint("`use \"lib/NAME.cotl\" as NAME`"),
            );
        };
        self.bump();
        let text = self.text_at(text);
        if !self.is_word(0, "as") {
            let span = token.span.to(path.span);
            return self.stop(
                Found::syntax(span, "`use` names the file that it takes")
                    .hint("`use \"lib/NAME.cotl\" as NAME`"),
            );
        }
        self.bump();
        let name = self.word("this file's name for the other")?;
        // The line is complete before it, so it stands there or not at all.
        let only = match self.is_word(0, "only") && !self.at_end() {
            true => Some(self.only()?),
            false => None,
        };
        Ok(ItemKind::Use {
            path: text,
            path_span: path.span,
            name,
            only,
        })
    }

    /// `"only" "[" [ text { "," text } [ "," ] ] "]"`, after a `use`.
    fn only(&mut self) -> Read<Only> {
        let word = self.bump();
        if !self.is_mark(0, Mark::SquareOpen) || self.at_end() {
            let message = "`only` takes the list of what may be used through the file";
            return self.stop(Found::syntax(word.span, message).hint(ONLY));
        }
        let open = self.bump();
        self.open += 1;
        let names = self.only_names();
        self.open -= 1;
        let names = names?;
        let close = self.mark(Mark::SquareClose, "`]`, or `,` and another name")?;
        Ok(Only {
            span: open.span.to(close.span),
            names,
        })
    }

    fn only_names(&mut self) -> Read<Vec<(Box<str>, Span)>> {
        let mut names = Vec::new();
        while !self.is_mark(0, Mark::SquareClose) {
            let token = self.peek();
            let Kind::Text(text) = token.kind else {
                let message = format!(
                    "{} where the name of a fact or of an action was expected, in quotes",
                    self.shown(token)
                );
                return self.stop(Found::syntax(token.span, message).hint(ONLY));
            };
            self.bump();
            names.push((self.text_at(text), token.span));
            if !self.is_mark(0, Mark::Comma) {
                break;
            }
            let comma = self.bump();
            if self.closes_after(comma, Mark::SquareClose, "name") {
                break;
            }
        }
        Ok(names)
    }

    /// `function = "fn" word "(" [ param { "," param } [ "," ] ] ")" ( "=" body | block )`
    fn function(&mut self) -> Read<ItemKind> {
        self.bump();
        let name = self.word("the name of a function")?;
        let params = self.params()?;
        let body = if self.is_mark(0, Mark::Is) {
            self.bump();
            FunctionBody::Value(self.body()?)
        } else if self.is_mark(0, Mark::CurlyOpen) {
            let loops = std::mem::replace(&mut self.loops, 0);
            self.in_function = true;
            let block = self.block();
            self.in_function = false;
            self.loops = loops;
            FunctionBody::Steps(block?)
        } else {
            let token = self.peek();
            let message = format!(
                "{} where the value or the block of a function was expected",
                self.shown(token)
            );
            return self.stop(Found::syntax(token.span, message).hint(
                "`fn NAME(…) = VALUE`, or `fn NAME(…) { }` with the steps that only compute",
            ));
        };
        Ok(ItemKind::Function(Function { name, params, body }))
    }

    /// `action = "action" word "(" [ param { "," param } [ "," ] ] ")" block`
    fn action(&mut self) -> Read<ItemKind> {
        self.bump();
        let name = self.word("the name of an action")?;
        let params = self.params()?;
        if self.is_mark(0, Mark::Is) {
            let token = self.peek();
            return self.stop(
                Found::syntax(token.span, "an action is steps in a block")
                    .hint("`action NAME(…) { STEPS }`; what only computes is `fn NAME(…) = VALUE`"),
            );
        }
        let loops = std::mem::replace(&mut self.loops, 0);
        let block = self.block();
        self.loops = loops;
        Ok(ItemKind::Action(Action {
            name,
            params,
            block: block?,
        }))
    }

    /// `"(" [ param { "," param } [ "," ] ] ")"`, where `param = word [ ":" type ] [ "=" value ]`
    fn params(&mut self) -> Read<Vec<Param>> {
        self.mark(Mark::RoundOpen, "`(` and the parameters")?;
        self.open += 1;
        let params = self.params_inside();
        self.open -= 1;
        let params = params?;
        self.mark(Mark::RoundClose, "`)`, or `,` and another parameter")?;
        Ok(params)
    }

    fn params_inside(&mut self) -> Read<Vec<Param>> {
        let source = self.source;
        let mut params: Vec<Param> = Vec::new();
        let mut names: HashSet<&str> = HashSet::default();
        while !self.is_mark(0, Mark::RoundClose) {
            let name = self.word("the name of a parameter")?;
            if !names.insert(name.span.of(source)) {
                return self.stop(Found::syntax(
                    name.span,
                    format!("two parameters are named `{}`", name.text),
                ));
            }
            let kind = if self.is_mark(0, Mark::Colon) {
                self.bump();
                Some(self.kind()?)
            } else {
                None
            };
            let default = if self.is_mark(0, Mark::Is) {
                Some(self.after_word()?)
            } else {
                None
            };
            params.push(Param {
                name,
                kind,
                default,
            });
            if !self.is_mark(0, Mark::Comma) {
                break;
            }
            let comma = self.bump();
            if self.closes_after(comma, Mark::RoundClose, "parameter") {
                break;
            }
        }
        Ok(params)
    }

    /// `type = "text" | "int" | "num" | "duration" | "time" | "bytes" | "bool" | "list" | "words" | "record" | "any" | text { "|" text }`
    fn kind(&mut self) -> Read<(Type, Span)> {
        let token = self.peek();
        if let Kind::Text(_) = token.kind {
            let mut texts = Vec::new();
            loop {
                let Kind::Text(text) = self.peek().kind else {
                    return self.expected("a text of the type");
                };
                self.bump();
                texts.push(self.text_at(text));
                if !self.is_mark(0, Mark::Bar) {
                    break;
                }
                self.bump();
            }
            return Ok((Type::OneOf(texts), token.span.to(self.last())));
        }
        let kind = match self.word_ahead(0) {
            Some("any") => Type::Any,
            Some("text") => Type::Text,
            Some("int") => Type::Int,
            Some("num") => Type::Num,
            Some("duration") => Type::Duration,
            Some("time") => Type::Time,
            Some("bytes") => Type::Bytes,
            Some("bool") => Type::Bool,
            Some("list") => Type::List,
            Some("words") => Type::Words,
            Some("record") => Type::Record,
            other => {
                let found = Found::syntax(token.span, format!("{} is no type", self.shown(token)));
                let found = match other {
                    Some("str" | "string") => found.fix("text"),
                    Some("integer" | "number") => found.fix(if other == Some("number") { "num" } else { "int" }),
                    Some("float" | "double") => found.fix("num"),
                    Some("boolean") => found.fix("bool"),
                    Some("datetime" | "timestamp") => found.fix("time"),
                    Some("timedelta") => found.fix("duration"),
                    Some("bytearray" | "blob" | "binary") => found.fix("bytes"),
                    Some("array") => found.fix("list"),
                    Some("dict" | "map" | "object") => found.fix("record"),
                    _ => found.hint(
                        "the types are text, int, num, duration, time, bytes, bool, list, words, record and any, and texts with `|` between them: \"a\" | \"b\"",
                    ),
                };
                return self.stop(found);
            }
        };
        self.bump();
        Ok((kind, token.span))
    }

    /// `rule = "on" trigger { "," trigger } { modifier } [ "when" value ] ( block | "=>" value )`
    fn rule(&mut self) -> Read<ItemKind> {
        self.bump();
        let mut triggers = Vec::new();
        loop {
            let name = self.name("the name of an event")?;
            // `trigger = name [ text | number | duration | bytes ]`
            let asked = match self.peek().kind {
                Kind::Text(_) | Kind::Int | Kind::Num | Kind::Duration | Kind::Bytes(_)
                    if self.here() =>
                {
                    Some(self.atom()?)
                }
                _ => None,
            };
            triggers.push(Trigger { name, asked });
            if !self.is_mark(0, Mark::Comma) {
                break;
            }
            self.bump();
        }
        let mut modifiers = Vec::new();
        while let Some(modifier) = self.modifier()? {
            modifiers.push(modifier);
        }
        let mut when = None;
        if self.is_word(0, "when") {
            let start = self.bump().span;
            self.when_open = Some(self.open);
            let value = self.value();
            self.when_open = None;
            let value = value?;
            let written = start.to(value.span);
            when = Some(value);
            // The grammar keeps one order: a modifier after `when` is told of, with the fix.
            let mut late = Vec::new();
            while let Some(modifier) = self.modifier()? {
                late.push(modifier);
            }
            if let (Some(first), Some(last)) = (late.first(), late.last()) {
                let moved = first.span.to(last.span);
                let fix = format!("{} {}", moved.of(self.source), written.of(self.source));
                self.found(
                    Found::syntax(
                        written.to(moved),
                        "the modifiers of a rule stand before its `when`",
                    )
                    .fix(fix),
                );
                modifiers.append(&mut late);
            }
        }
        if when.is_none()
            && let Some(needs) = modifiers
                .iter()
                .find(|modifier| !matches!(modifier.kind, ModifierKind::Mode(_)))
        {
            let word = needs
                .span
                .of(self.source)
                .split_whitespace()
                .next()
                .unwrap_or("");
            let span = needs.span;
            self.found(
                Found::syntax(
                    span,
                    format!("`{word}` needs a `when`: it is the condition whose time is kept"),
                )
                .hint("`on EVENT held 2m when CONDITION { }`"),
            );
        }
        let then = if self.is_mark(0, Mark::Arrow) {
            self.bump();
            Then::Value(self.value()?)
        } else if self.is_mark(0, Mark::CurlyOpen) {
            let loops = std::mem::replace(&mut self.loops, 0);
            let block = self.block();
            self.loops = loops;
            Then::Steps(block?)
        } else {
            let token = self.peek();
            let message = format!(
                "{} where the steps or the answer of a rule were expected",
                self.shown(token)
            );
            return self.stop(Found::syntax(token.span, message).hint(
                "`on EVENT when CONDITION { STEPS }`, or `on EVENT when CONDITION => VALUE`",
            ));
        };
        Ok(ItemKind::Rule(Rule {
            triggers,
            modifiers,
            when,
            then,
        }))
    }

    /// `modifier = "held" duration | "every" duration
    ///           | "mode" ( "single" | "restart" | "queue" [ number ] | "parallel" [ number ] )`
    ///
    /// These words are the language's only where what a modifier has follows them.
    fn modifier(&mut self) -> Read<Option<Modifier>> {
        let token = self.peek();
        let kind = match self.word_ahead(0) {
            Some(word @ ("held" | "every")) if self.ahead(1).kind == Kind::Duration => {
                self.bump();
                let duration = self.bump();
                let value = Value {
                    kind: ValueKind::Duration(self.duration(duration.span)?),
                    span: duration.span,
                };
                if word == "held" {
                    ModifierKind::Held(value)
                } else {
                    ModifierKind::Every(value)
                }
            }
            Some(word @ ("held" | "every"))
                if matches!(self.ahead(1).kind, Kind::Int | Kind::Num) =>
            {
                let number = self.ahead(1);
                return self.stop(
                    Found::syntax(
                        number.span,
                        format!("`{word}` takes a duration, which has its unit"),
                    )
                    .hint("the units are ms, s, m, h and d: `held 2m`, `every 15m`"),
                );
            }
            Some("mode") => {
                let mode = match self.word_ahead(1) {
                    Some("single") => Mode::Single,
                    Some("restart") => Mode::Restart,
                    Some("queue") => Mode::Queue(None),
                    Some("parallel") => Mode::Parallel(None),
                    _ => return Ok(None),
                };
                self.bump();
                self.bump();
                let most = if self.peek().kind == Kind::Int && self.here() {
                    let number = self.bump();
                    match whole(self.text_of(number)).and_then(|most| u32::try_from(most).ok()) {
                        Some(most) if most >= 1 => Some(most),
                        _ => {
                            return self.stop(Found::syntax(
                                number.span,
                                "the number of a `mode` is a whole number, 1 or more",
                            ));
                        }
                    }
                } else {
                    None
                };
                ModifierKind::Mode(match (mode, most) {
                    (Mode::Queue(_), most) => Mode::Queue(most),
                    (Mode::Parallel(_), most) => Mode::Parallel(most),
                    (mode, None) => mode,
                    (mode, Some(_)) => {
                        let span = self.last();
                        self.found(Found::syntax(span, "this mode takes no number").fix(""));
                        mode
                    }
                })
            }
            _ => return Ok(None),
        };
        Ok(Some(Modifier {
            kind,
            span: token.span.to(self.last()),
        }))
    }

    /// `example = "example" value [ "given" value ] expected`, and
    /// `expected = ( "gives" | "fails" ) value [ "keeps" value ] | "keeps" value`
    fn example(&mut self) -> Read<ItemKind> {
        self.bump();
        let value = self.value()?;
        let given = if self.is_word(0, "given") {
            Some(self.after_word()?)
        } else {
            None
        };
        // `fails` and `keeps` are words of the language here alone, and names everywhere
        // else.
        let fails = self.is_word(0, "fails");
        let wanted = if fails || self.is_word(0, "gives") {
            Some(self.after_word()?)
        } else {
            None
        };
        let keeps = if self.is_word(0, "keeps") {
            Some(self.after_word()?)
        } else {
            None
        };
        if wanted.is_none() && keeps.is_none() {
            let token = self.peek();
            let message = format!("{} where `gives` was expected", self.shown(token));
            return self.stop(Found::syntax(token.span, message).hint(
                "`example VALUE gives VALUE`, or `example VALUE given RECORD gives VALUE`, and `fails FAILURE` in the place of `gives VALUE` for a failure that must come; `keeps RECORD` says what a run leaves in the kept values",
            ));
        }
        Ok(ItemKind::Example(Box::new(Example {
            value,
            given,
            wanted,
            fails,
            keeps,
        })))
    }
}

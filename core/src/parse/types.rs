//! The types of parameters and of fields, and the records that a file declares.

use crate::tables::HashSet;

use super::{Parser, Read};
use crate::finding::Found;
use crate::host::nearest_within;
use crate::names::NEAR_WORK;
use crate::span::Span;
use crate::token::{Kind, Mark};
use crate::tree::{
    Declared, DeclaredOf, ItemKind, Key, Member, Name, Type, Value, ValueKind, Word,
};

/// The names of the types of the language.
const NAMES: [&str; 11] = [
    "text", "int", "num", "duration", "time", "bytes", "bool", "list", "words", "record", "any",
];

/// The types that the language names, for a hint.
const TYPES: &str = "the types are text, int, num, duration, time, bytes, bool, list, words, record and any, a list of a type as `[text]`, texts with `|` between them as \"a\" | \"b\", and the records that a file declares";

/// What is said of `record NAME = [any]`.
const ANY_ELEMENTS: &str =
    "a declared list says what its elements are, and `any` says nothing of them";

/// The type that a word names: the words that no declared record may have.
fn type_named(word: &str) -> Option<Type> {
    Some(match word {
        "any" => Type::Any,
        "text" => Type::Text,
        "int" => Type::Int,
        "num" => Type::Num,
        "duration" => Type::Duration,
        "time" => Type::Time,
        "bytes" => Type::Bytes,
        "bool" => Type::Bool,
        "list" => Type::List,
        "words" => Type::Words,
        "record" => Type::Record,
        _ => return None,
    })
}

/// The type of this language for the word of another.
fn type_elsewhere(word: &str) -> Option<&'static str> {
    Some(match word {
        "str" | "string" | "String" => "text",
        "integer" | "i64" | "Int" => "int",
        "number" | "float" | "double" | "f64" => "num",
        "boolean" => "bool",
        "datetime" | "timestamp" => "time",
        "timedelta" => "duration",
        "bytearray" | "blob" | "binary" => "bytes",
        "array" | "List" | "Array" => "list",
        "dict" | "map" | "object" => "record",
        _ => return None,
    })
}

/// Whether a word names a list of any elements, here or in another language.
fn names_a_list(word: &str) -> bool {
    matches!(word, "list" | "array" | "List" | "Array")
}

/// Whether a value is written out: it holds no name, and nothing of it is computed. If it is
/// not, where the first such part of it stands.
pub(super) fn computed(value: &Value) -> Option<Span> {
    match &value.kind {
        ValueKind::None
        | ValueKind::Bool(_)
        | ValueKind::Int(_)
        | ValueKind::Num(_)
        | ValueKind::Duration(_)
        | ValueKind::Text { .. }
        | ValueKind::Bytes(_) => None,
        ValueKind::Negative(of) => match of.kind {
            ValueKind::Int(_) | ValueKind::Num(_) | ValueKind::Duration(_) => None,
            _ => Some(value.span),
        },
        ValueKind::List(elements) => elements.iter().find_map(computed),
        ValueKind::Record(fields) => fields.iter().find_map(|field| match &field.key {
            Key::Computed(key) | Key::Use(key) => Some(key.span),
            Key::Word(_) | Key::Text(_) => computed(&field.value),
        }),
        _ => Some(value.span),
    }
}

/// What stands behind a name in a head: its type, and the value after `=`.
type Typed = (Option<(Type, Span)>, Option<Value>);

impl Parser<'_> {
    /// `record = "record" word ( "{" member { "," member } [ "," ] "}" | "=" name "|" name { "|" name } | "=" "[" type "]" )`
    pub(super) fn declared(&mut self) -> Read<ItemKind> {
        self.bump();
        let name = self.word("the name of a declared record")?;
        if type_named(&name.text).is_some() {
            let message = format!(
                "`{}` is a type of the language, and names no other",
                name.text
            );
            self.found(Found::syntax(name.span, message));
        }
        self.declared.insert(name.text.clone());
        if self.is_mark(0, Mark::Is) {
            let of = self.behind_is(&name)?;
            return Ok(ItemKind::Record(Declared { name, of }));
        }
        if !self.is_mark(0, Mark::CurlyOpen) {
            let token = self.peek();
            let message = format!(
                "{} where the fields of a record were expected",
                self.shown(token)
            );
            let hint = format!(
                "`record {0} {{ FIELD: TYPE, … }}`, `record {0} = A | B` for one of several records, or `record {0} = [TYPE]` for a list",
                name.text
            );
            return self.stop(Found::syntax(token.span, message).hint(hint));
        }
        let open = self.bump();
        self.open += 1;
        let fields = self.members();
        self.open -= 1;
        let fields = fields?;
        let close = self.mark(Mark::CurlyClose, "`}`, or `,` and another field")?;
        if fields.is_empty() {
            let message = "a declared record has at least one field";
            let hint = "the type `record` takes a record with any fields";
            self.found(Found::syntax(open.span.to(close.span), message).hint(hint));
        }
        let of = DeclaredOf::Fields(open.span.to(close.span), fields);
        Ok(ItemKind::Record(Declared { name, of }))
    }

    /// `"=" ( name "|" name { "|" name } | "[" type "]" )`: the records of which one is declared
    /// to be one, or the type of a list.
    fn behind_is(&mut self, of: &Word) -> Read<DeclaredOf> {
        let sign = self.bump().span;
        // `record NAME = { … }` of one who has seen a type written so.
        if self.is_mark(0, Mark::CurlyOpen) {
            let message = "the fields of a record stand directly behind its name";
            return self.stop(Found::syntax(sign, message).fix(""));
        }
        let in_brackets = self.is_mark(0, Mark::SquareOpen);
        let (kind, span) = self.kind()?;
        // One that was told of is a list as well: `review[]`, and `[any]`.
        let is_list = in_brackets || matches!(kind, Type::ListOf(_));
        if is_list && !self.is_mark(0, Mark::Bar) {
            if let (Type::List, Some(found)) = (&kind, self.findings.last_mut()) {
                // `list`, which is what the finding has, is no declaration.
                (found.message, found.fix) = (ANY_ELEMENTS.into(), None);
                found.hint = Some(
                    "the type `list` takes a list of any elements, and needs no declaration".into(),
                );
            }
            return Ok(DeclaredOf::List(kind, span));
        }
        Ok(DeclaredOf::Several(self.several(of, (kind, span))?))
    }

    /// `name "|" name { "|" name }`, of which the first was read. Each is a word that this
    /// file declares, or one behind the name of a used file.
    fn several(&mut self, of: &Word, first: (Type, Span)) -> Read<Vec<Name>> {
        let mut names = Vec::new();
        let mut is_whole = true;
        let mut next = first;
        loop {
            let (kind, span) = next;
            match kind {
                Type::Named(name) => names.push(*name),
                _ => {
                    let shown = span.of(self.source);
                    let message = format!(
                        "`{}` is one of several declared records, and `{shown}` is none",
                        of.text
                    );
                    let hint = "`record NAME = A | B`, where `A` and `B` are declared with their fields, or `record NAME = [TYPE]` for a list";
                    self.found(Found::syntax(span, message).hint(hint));
                    is_whole = false;
                }
            }
            if !self.is_mark(0, Mark::Bar) {
                break;
            }
            self.bump();
            next = self.kind_alone()?;
        }
        if is_whole && names.len() == 1 {
            let message = format!(
                "`{}` is one of two records or more, and this names one",
                of.text
            );
            let hint = "`record NAME = A | B`, or `record NAME = [TYPE]` for a list; one record is named by its own name";
            self.found(Found::syntax(of.span, message).hint(hint));
        }
        Ok(names)
    }

    /// `member = ( word | text ) ":" type [ "=" written ]`
    fn members(&mut self) -> Read<Vec<Member>> {
        let mut members: Vec<Member> = Vec::new();
        let mut names: HashSet<Box<str>> = HashSet::default();
        while !self.is_mark(0, Mark::CurlyClose) {
            let token = self.peek();
            let text = match token.kind {
                Kind::Word => self.text_of(token).into(),
                Kind::Text(text) => self.text_at(text),
                _ => return self.expected("the name of a field"),
            };
            self.bump();
            let name = Word {
                text,
                span: token.span,
            };
            if !names.insert(name.text.clone()) {
                let message = format!("two fields are named `{}`", name.text);
                self.found(Found::syntax(name.span, message));
            }
            let (kind, default) = self.typed(&name)?;
            let Some(kind) = kind else {
                let message = format!("the field `{}` has no type", name.text);
                let hint = format!("`{}: TYPE`; the type `any` takes every value", name.text);
                return self.stop(Found::syntax(name.span, message).hint(hint));
            };
            if let Some(span) = default.as_ref().and_then(computed) {
                self.found(
                    Found::syntax(span, "the value after `=` of a field is written out").hint(
                        "a text, a number, a duration, bytes, `true`, `false`, `none`, or a list or a record of these",
                    ),
                );
            }
            // Of those on one line the first has the comment, and on the line of the `{` it is
            // that of the record.
            let comment = if token.first {
                self.comment_above(token.line)
            } else {
                Vec::new()
            };
            members.push(Member {
                name,
                kind,
                default,
                comment,
            });
            if self.is_mark(0, Mark::Comma) {
                let comma = self.bump();
                if self.closes_after(comma, Mark::CurlyClose, "field") {
                    break;
                }
            } else if !self.lacks_a_comma() {
                break;
            }
        }
        Ok(members)
    }

    /// Whether another field follows where the comma before it is not there, or is a `;`:
    /// it is told, and the fields go on.
    fn lacks_a_comma(&mut self) -> bool {
        let message = "the fields of a record have a comma between them";
        if self.is_mark(0, Mark::Semicolon) {
            let semicolon = self.bump().span;
            let last = self.is_mark(0, Mark::CurlyClose) && !self.peek().first;
            let fix = if last { "" } else { "," };
            self.found(Found::syntax(semicolon, message).fix(fix));
            return true;
        }
        let next = self.peek();
        let is_name = matches!(next.kind, Kind::Word | Kind::Text(_));
        if !is_name || self.ahead(1).kind != Kind::Mark(Mark::Colon) {
            return false;
        }
        let last = self.last();
        // Where the text up to here is mended already, the comma stands behind that: two
        // that do not know of each other would leave it in the middle.
        let mended = self.findings.iter_mut().find_map(|found| {
            let (start, end) = (found.span.start, found.span.end);
            let is_here = start <= last.end && last.end <= end;
            found.fix.as_mut().filter(|_| is_here)
        });
        let found = Found::syntax(last, message);
        match mended {
            Some(fix) => {
                fix.push(',');
                self.found(found);
            }
            None => self.found(found.fix(format!("{},", last.of(self.source)))),
        }
        true
    }

    /// What stands behind the name of a parameter or of a field: `[ ":" type ] [ "=" value ]`.
    ///
    /// Other languages write what may be left out as `name?: TYPE`, `TYPE?` or `TYPE | none`.
    pub(super) fn typed(&mut self, name: &Word) -> Read<Typed> {
        let mut question = self.question(name.span);
        let kind = if self.is_mark(0, Mark::Colon) {
            self.bump();
            Some(self.kind()?)
        } else {
            None
        };
        let mut nothing = None;
        if let Some((_, span)) = &kind {
            question = question.or_else(|| self.question(*span));
            if self.is_mark(0, Mark::Bar) && self.names_nothing(1) {
                self.bump();
                let word = self.bump();
                nothing = Some(Span {
                    // Behind a `?` of the type, which has a mend of its own.
                    start: question.map_or(span.end, |at| at.end.max(span.end)),
                    end: word.span.end,
                });
            }
        }
        let default = if self.is_mark(0, Mark::Is) {
            Some(self.after_word()?)
        } else {
            None
        };
        let behind = if default.is_none() { " = none" } else { "" };
        let message = || {
            format!(
                "`{}` may be left out where a value stands after `=`",
                name.text
            )
        };
        if let Some(span) = nothing {
            // Where a `?` was told of, that says the value.
            let fix = if question.is_some() { "" } else { behind };
            self.found(Found::syntax(span, message()).fix(fix));
        }
        if let (Some(at), Some((_, of))) = (question, &kind) {
            // What stands between the `?` and the end of the type stays as it is written.
            let after = Span {
                start: at.end,
                end: of.end.max(at.end),
            };
            let fix = format!("{}{behind}", after.of(self.source));
            let whole = at.to(after);
            if let Some(told) = self.findings.iter_mut().find(|found| found.span == at) {
                (told.span, told.message) = (whole, message());
                (told.hint, told.fix) = (None, Some(fix));
            }
        }
        Ok((kind, default))
    }

    /// Where a `?` stands directly behind what ends there: the text was told of it, since
    /// no mark of the language is one.
    fn question(&self, before: Span) -> Option<Span> {
        let rest = self.source.as_bytes().get(before.end as usize..)?;
        (rest.first() == Some(&b'?') && rest.get(1) != Some(&b'?')).then_some(Span {
            start: before.end,
            end: before.end + 1,
        })
    }

    /// Whether the word so many tokens ahead is what a language calls no value.
    fn names_nothing(&self, by: usize) -> bool {
        matches!(
            self.word_ahead(by),
            Some("none" | "null" | "None" | "nil" | "undefined")
        )
    }

    /// `type = "text" | "int" | … | text { "|" text } | "[" type "]" | [ word "." ] word`
    fn kind(&mut self) -> Read<(Type, Span)> {
        let (kind, span) = self.kind_alone()?;
        // `TYPE[]` of another language.
        if !self.is_mark(0, Mark::SquareOpen)
            || !self.is_mark(1, Mark::SquareClose)
            || self.peek().span.start != span.end
        {
            return Ok((kind, span));
        }
        self.bump();
        let whole = span.to(self.bump().span);
        Ok((self.list_of(kind, span, whole), whole))
    }

    /// Tells of a list of a type that another language writes, and gives the list.
    fn list_of(&mut self, kind: Type, inside: Span, whole: Span) -> Type {
        let is_any = kind == Type::Any;
        let fix = if is_any {
            "list".to_owned()
        } else {
            format!("[{}]", inside.of(self.source).trim())
        };
        let message = format!("a list of a type is written `{fix}`");
        self.found(Found::syntax(whole, message).fix(fix));
        if is_any {
            Type::List
        } else {
            Type::ListOf(Box::new((kind, inside)))
        }
    }

    fn kind_alone(&mut self) -> Read<(Type, Span)> {
        let token = self.peek();
        if let Kind::Text(_) = token.kind {
            let mut texts = Vec::new();
            loop {
                let Kind::Text(text) = self.peek().kind else {
                    return self.expected("a text of the type");
                };
                self.bump();
                texts.push(self.text_at(text));
                if !self.is_mark(0, Mark::Bar) || self.names_nothing(1) {
                    break;
                }
                self.bump();
            }
            return Ok((Type::OneOf(texts), token.span.to(self.last())));
        }
        if self.is_mark(0, Mark::SquareOpen) {
            self.bump();
            let (kind, inside, close) = self.kind_inside(Mark::SquareClose)?;
            let span = token.span.to(close);
            if kind == Type::Any {
                let message = "`[any]` is a list of any elements, which is `list`";
                self.found(Found::syntax(span, message).fix("list"));
                return Ok((Type::List, span));
            }
            return Ok((Type::ListOf(Box::new((kind, inside))), span));
        }
        let Some(word) = self.word_ahead(0) else {
            let message = format!("{} is no type", self.shown(token));
            return self.stop(Found::syntax(token.span, message).hint(TYPES));
        };
        // `lib.release`: a word with a dot behind it is the name of a file, whatever it is.
        if self.is_mark(1, Mark::Dot) {
            let name = self.name("the name of a type")?;
            if let Some(more) = name.words.get(2) {
                let span = more.span;
                return self.stop(
                    Found::syntax(span, "a type has one dot at most")
                        .hint("`NAME` is a record that this file declares, and `FILE.NAME` one of a file that it uses"),
                );
            }
            let span = name.span();
            return Ok((Type::Named(Box::new(name)), span));
        }
        // `list[TYPE]` and `list<TYPE>` of other languages.
        let close = match self.ahead(1).kind {
            _ if !names_a_list(word) => None,
            Kind::Mark(Mark::SquareOpen) if !self.is_mark(2, Mark::SquareClose) => {
                Some(Mark::SquareClose)
            }
            Kind::Mark(Mark::Less) => Some(Mark::Greater),
            _ => None,
        };
        if let Some(close) = close {
            self.bump();
            self.bump();
            let (kind, inside, end) = self.kind_inside(close)?;
            let whole = token.span.to(end);
            return Ok((self.list_of(kind, inside, whole), whole));
        }
        if let Some(kind) = type_named(word) {
            self.bump();
            return Ok((kind, token.span));
        }
        let name = self.name("the name of a type")?;
        self.types.push(name.words[0].clone());
        Ok((Type::Named(Box::new(name)), token.span))
    }

    /// The type inside a bracket that was taken, with where it stands, and where the
    /// bracket ends.
    fn kind_inside(&mut self, close: Mark) -> Read<(Type, Span, Span)> {
        self.enter()?;
        self.open += 1;
        let inside = self.kind();
        self.open -= 1;
        self.depth -= 1;
        let (kind, span) = inside?;
        let shown = if close == Mark::Greater { "`>`" } else { "`]`" };
        let end = self.mark(close, &format!("{shown} after the type"))?;
        Ok((kind, span, end.span))
    }

    /// Tells of each word that stands for a type and names none: neither the language has
    /// it, nor is it a record that the file declares.
    pub(super) fn unknown_types(&mut self) {
        let mut left = NEAR_WORK;
        for word in std::mem::take(&mut self.types) {
            if self.declared.contains(&word.text) || self.findings.full() {
                continue;
            }
            let found = Found::syntax(word.span, format!("`{}` is no type", word.text));
            let found = match type_elsewhere(&word.text) {
                Some(other) => found.fix(other),
                None => {
                    let known = self.declared.iter().map(|name| &**name);
                    let near = nearest_within(&word.text, known.chain(NAMES), &mut left);
                    // Where one is near, what else there is helps nobody.
                    match near.is_empty() {
                        true => found.hint(TYPES),
                        false => found.nearest(near),
                    }
                }
            };
            self.found(found);
        }
    }
}

//! What is given to a function, a fact, an answer or an action, against what it takes:
//! the count, the names, and the kind of a value where the text shows it (RFC 0017,
//! "The language: functions" and "steps").
//!
//! What takes arguments is read once, as a [`Callee`], and a use of it then costs what
//! the use writes: a file with one long head and many uses of it is read in time in
//! proportion to its text.

use crate::tables::{HashMap, HashSet};
use std::borrow::Cow;
use std::rc::Rc;

use super::records::Records;
use super::values::{kinds_taken, taken};
use super::{Finder, Head, Local, Used, listed};
use crate::about::{About, Spot, Why};
use crate::failure::Work;
use crate::finding::{Code, Found};
use crate::fits::no_address_said;
use crate::functions::{self, Function, KindSet, Takes};
use crate::host::{Mounted, nearest_within};
use crate::hosts::{self, Known};
use crate::json::Json;
use crate::one_of::OneOf;
use crate::ops::negative;
use crate::pack::{Kinds, Limits, Schema, Words};
use crate::span::Span;
use crate::tree::{
    Argument, Given, Key, Operator, Param, Quantity, TextPart, Type, Value, ValueKind, Word,
};
use crate::value::{Kind, Value as Data};

/// A parameter, whatever declares it: the table of the language, a pack, or a head of
/// the file.
pub(super) struct Slot<'s> {
    pub(super) name: &'s str,
    /// Whether it must be given.
    pub(super) needed: bool,
    pub(super) takes: Takes,
    /// What a value for it must fit, where that is declared.
    pub(super) schema: Option<Cow<'s, Schema>>,
    /// Whether it is a parameter of an action of the file that names no type, and so
    /// is a text.
    pub(super) untyped: bool,
    /// Where its name stands, if a head of this file declares it.
    pub(super) at: Option<Span>,
    /// The kinds of value that a function of the language takes for it.
    pub(super) kinds: Option<KindSet>,
    /// The least whole number that a function of the language takes for it.
    pub(super) least: Option<functions::Least>,
}

impl<'s> Slot<'s> {
    pub(super) fn of_function(param: &'s functions::Param) -> Self {
        let words = param.words.map(|words| {
            Cow::Owned(Schema {
                one_of: Some(Box::new(OneOf::new(
                    words.map(|word| Json::Text(word.to_owned())).to_vec(),
                ))),
                ..only(Kinds::TEXT)
            })
        });
        Self {
            name: param.name,
            needed: !param.optional,
            takes: param.takes,
            // A schema says of the kind as well.
            kinds: words.is_none().then_some(param.kinds),
            schema: words,
            untyped: false,
            at: None,
            least: param.least,
        }
    }

    /// A parameter of a head of the file. One of an action that has no type is a text,
    /// and one of a function takes any value. Where the value after `=` is `none`, the
    /// parameter takes `none` beside its type: that is how a head says "not given".
    pub(super) fn of_param(
        param: &'s Param,
        of_action: bool,
        records: &Records,
        used: &[Used<'_>],
    ) -> Self {
        let mut schema = match &param.kind {
            Some((Type::Any, _)) => None,
            Some((kind, _)) => Some(schema_of(kind, records, used)),
            None if of_action => Some(only(Kinds::TEXT)),
            None => None,
        };
        if let (Some(schema), Some(ValueKind::None)) =
            (&mut schema, param.default.as_ref().map(|value| &value.kind))
        {
            schema.kinds = schema.kinds.with(Kinds::NULL);
            if let Some(values) = &mut schema.one_of {
                **values = values.with_none();
            }
        }
        Self {
            name: &param.name.text,
            needed: param.default.is_none(),
            takes: Takes::Value,
            schema: schema.map(Cow::Owned),
            untyped: of_action && param.kind.is_none(),
            at: Some(param.name.span),
            kinds: None,
            least: None,
        }
    }

    /// A parameter of a head of a file that this one uses.
    pub(super) fn of_head(head: &'s Head) -> Self {
        Self {
            name: &head.name,
            needed: head.needed,
            takes: Takes::Value,
            schema: head.schema.as_ref().map(Cow::Borrowed),
            untyped: head.untyped,
            at: None,
            kinds: None,
            least: None,
        }
    }

    /// The parameters that a pack gives as the schema of an object, in its order.
    pub(super) fn of_schema(schema: &'s Schema) -> Vec<Self> {
        let slot = |(name, property): &'s (Words, Schema)| Self {
            name,
            needed: schema.required.iter().any(|of| *of == **name),
            takes: Takes::Value,
            schema: Some(Cow::Borrowed(property)),
            untyped: false,
            at: None,
            kinds: None,
            least: None,
        };
        schema.properties.iter().map(slot).collect()
    }
}

fn only(kinds: Kinds) -> Schema {
    Schema {
        kinds,
        ..Schema::any()
    }
}

/// What a parameter takes by its type. A value that goes from one unit of a file to
/// another is no JSON on its way, so each type takes its own kind of value alone.
fn schema_of(kind: &Type, records: &Records, used: &[Used<'_>]) -> Schema {
    match kind {
        Type::Any => Schema::any(),
        Type::Text => only(Kinds::TEXT),
        Type::Int => only(Kinds::INTEGER),
        Type::Num => only(Kinds::NUM),
        Type::Duration => only(Kinds::DURATION),
        Type::Time => only(Kinds::TIME),
        Type::Bytes => only(Kinds::BYTES),
        Type::Bool => only(Kinds::BOOLEAN),
        Type::List => only(Kinds::ARRAY),
        Type::Words => Schema {
            items: Some(Box::new(only(Kinds::TEXT))),
            ..only(Kinds::ARRAY)
        },
        // What fields a declared record has, and what elements a list, is read by its declaration.
        Type::Named(name) if records.elements(name, used).is_some() => only(Kinds::ARRAY),
        Type::Record | Type::Named(_) => only(Kinds::OBJECT),
        Type::ListOf(of) => Schema {
            items: Some(Box::new(schema_of(&of.0, records, used))),
            ..only(Kinds::ARRAY)
        },
        Type::OneOf(texts) => Schema {
            one_of: Some(Box::new(one_of(texts))),
            ..only(Kinds::TEXT)
        },
    }
}

/// The texts that a type of a file names.
pub(super) fn one_of(texts: &[Box<str>]) -> OneOf {
    let all = texts.iter().map(|text| Json::Text(text.to_string()));
    OneOf::new(all.collect())
}

/// How something is used, as a hint shows it: `split(t, sep?)`.
pub(super) fn signature(name: &str, slots: &[Slot<'_>]) -> String {
    let params: Vec<String> = slots
        .iter()
        .map(|slot| {
            if slot.needed {
                slot.name.to_owned()
            } else {
                format!("{}?", slot.name)
            }
        })
        .collect();
    format!("{name}({})", params.join(", "))
}

/// What is used with arguments, read once: its parameters in their order, each found
/// by its name, and how many of them must be given.
pub(super) struct Callee<'s> {
    pub(super) slots: Vec<Slot<'s>>,
    position: HashMap<&'s str, usize>,
    needed: usize,
}

impl<'s> Callee<'s> {
    pub(super) fn new(slots: Vec<Slot<'s>>) -> Self {
        let position = slots
            .iter()
            .enumerate()
            .map(|(at, slot)| (slot.name, at))
            .collect();
        let needed = slots.iter().filter(|slot| slot.needed).count();
        Self {
            slots,
            position,
            needed,
        }
    }

    fn position(&self, name: &str) -> Option<usize> {
        self.position.get(name).copied()
    }
}

/// Which declaration a [`Callee`] was read from: the kind of thing, and where it lies
/// in memory, which is one place for as long as a file is read.
pub(super) type CalleeKey = (u8, usize);

/// The kinds of thing that take arguments, for a [`CalleeKey`].
pub(super) mod kind {
    pub(crate) const FUNCTION: u8 = 0;
    pub(crate) const ACTION: u8 = 1;
    pub(crate) const OF_LANGUAGE: u8 = 2;
    pub(crate) const OF_PACK: u8 = 3;
    pub(crate) const OF_USED: u8 = 4;
}

/// The parameters that one use has given.
#[derive(Default)]
struct Taken {
    slots: HashSet<usize>,
    /// How many of them must be given.
    needed: usize,
}

impl Taken {
    /// Marks a parameter as given, and says whether it was not given before.
    fn give(&mut self, callee: &Callee<'_>, slot: usize) -> bool {
        let new = self.slots.insert(slot);
        if new && callee.slots[slot].needed {
            self.needed += 1;
        }
        new
    }

    /// The parameters that must be given and were not: the message, which lists them, and
    /// its parts, which name the first.
    fn missing(&self, callee: &Callee<'_>, what: &Spot<'_>) -> Option<(String, About)> {
        if self.needed >= callee.needed {
            return None;
        }
        let slots = callee.slots.iter().enumerate();
        let names: Vec<&str> = slots
            .filter(|(at, slot)| slot.needed && !self.slots.contains(at))
            .map(|(_, slot)| slot.name)
            .collect();
        let about = Spot::Of(names.first()?, what).is(Why::Missing);
        let listing: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
        Some((format!("{what} needs {}", listed(&listing, "and")), about))
    }
}

/// What takes arguments by their names: an action or an answer.
pub(super) struct Taker<'s> {
    /// How a message names it: `` `notify` ``.
    pub(super) what: Spot<'s>,
    /// Its name alone.
    pub(super) name: &'s str,
    pub(super) callee: &'s Callee<'s>,
    /// Whether it takes no argument but those of its parameters.
    pub(super) closed: bool,
    /// The parameter that may be written first, without its name.
    pub(super) main: Option<&'s str>,
    /// Whether it is an action of the file, whose parameters have the order of its head.
    pub(super) of_file: bool,
}

impl Taker<'_> {
    /// How it is used, as a hint shows it: `notify TEXT title?=…`.
    fn shown(&self) -> String {
        let named = |slot: &Slot<'_>| {
            if slot.needed {
                format!("{}=…", slot.name)
            } else {
                format!("{}?=…", slot.name)
            }
        };
        let slots = self.callee.slots.iter();
        let mut parts = vec![self.name.to_owned()];
        parts.extend(self.main.map(str::to_uppercase));
        parts.extend(slots.filter(|slot| Some(slot.name) != self.main).map(named));
        format!("`{}`", parts.join(" "))
    }
}

/// What a call writes.
pub(super) struct Written<'a, 'b> {
    pub(super) main: Option<&'a Value>,
    /// The values after the first that stand without a name.
    pub(super) unnamed: &'b [&'a Value],
    pub(super) named: &'b [(&'a Word, &'a Value)],
    /// Where the name of what is used stands.
    pub(super) at: Span,
    /// Whether this is a step: the grammar then has a finding for the unnamed values,
    /// and this part gives it its fix.
    pub(super) step: bool,
}

impl<'a> Finder<'a> {
    /// What a declaration takes, read at its first use and kept for the others.
    pub(super) fn callee<T>(
        &mut self,
        kind: u8,
        of: &'a T,
        slots: impl FnOnce() -> Vec<Slot<'a>>,
    ) -> Rc<Callee<'a>> {
        let key: CalleeKey = (kind, std::ptr::from_ref(of).addr());
        let read = self
            .callees
            .entry(key)
            .or_insert_with(|| Rc::new(Callee::new(slots())));
        Rc::clone(read)
    }

    /// The values after `=` in a head, each against the type of its parameter.
    pub(super) fn defaults(&mut self, of: &str, params: &'a [Param], of_action: bool) {
        for param in params {
            let Some(default) = &param.default else {
                continue;
            };
            self.value(default);
            let slot = Slot::of_param(param, of_action, self.records, self.used);
            let Some(schema) = &slot.schema else { continue };
            let before = self.found.len();
            self.fits(default, schema, &Spot::Of(slot.name, &Spot::Named(of)));
            if slot.untyped {
                self.without_a_type(default, &slot, of, before);
            }
        }
    }

    /// Arguments that are taken in order, and by name but for a first one that must be
    /// given: those of a function and of a fact. That one is what the function works
    /// on, and its place says so.
    pub(super) fn in_order(
        &mut self,
        of: &str,
        callee: &Callee<'_>,
        arguments: &'a [Argument],
        span: Span,
    ) {
        let slots = &callee.slots;
        let what = Spot::Named(of);
        let shown = || format!("`{}`", signature(of, slots));
        let mut given = Taken::default();
        let mut placed = 0;
        let mut named: Option<&Word> = None;
        let mut extra: Option<Span> = None;
        for argument in arguments {
            let start = match &argument.value {
                Given::Value(value) => value.span,
                Given::Function { name, value } => name.span.to(value.span),
            };
            let slot = match &argument.name {
                None => {
                    if let Some(before) = named {
                        let message = format!(
                            "an argument without its name after `{}=`: those that are taken in order stand first",
                            before.text
                        );
                        self.report(
                            Found::error(Code::BadArguments, start, message)
                                .hint(shown())
                                .about(About::within_alone(of)),
                        );
                    }
                    placed += 1;
                    if placed > slots.len() {
                        extra = Some(extra.map_or(start, |extra| extra.to(start)));
                        self.unchecked(std::slice::from_ref(argument));
                        continue;
                    }
                    placed - 1
                }
                Some(name) => match callee.position(&name.text) {
                    None => {
                        let near = nearest_within(
                            &name.text,
                            slots.iter().map(|slot| slot.name),
                            &mut self.near,
                        );
                        let message = format!("{what} has no parameter `{}`", name.text);
                        let found = Found::error(Code::BadArguments, name.span, message)
                            .about(Spot::Of(&name.text, &what).is(Why::Unknown));
                        self.report(found.hint(shown()).nearest(near));
                        self.unchecked(std::slice::from_ref(argument));
                        continue;
                    }
                    // Where its name stands at that very place, the name alone is too
                    // much.
                    Some(slot) if slot == 0 && placed == 0 && slots[slot].needed => {
                        let message =
                            format!("`{}` of {what} stands first, without its name", name.text);
                        let mut found = Found::error(Code::BadArguments, name.span, message)
                            .hint(shown())
                            .about(Spot::Of(&name.text, &what).about());
                        if named.is_none() {
                            placed = 1;
                            found.span = Span {
                                start: name.span.start,
                                end: start.start,
                            };
                            found = found.fix("");
                        } else {
                            named = Some(name);
                        }
                        self.report(found);
                        slot
                    }
                    Some(slot) => {
                        named = Some(name);
                        slot
                    }
                },
            };
            if !given.give(callee, slot) {
                let at = Spot::Of(slots[slot].name, &what);
                self.report(
                    Found::error(Code::BadArguments, start, format!("{at} is given twice"))
                        .about(at.is(Why::Twice)),
                );
                self.unchecked(std::slice::from_ref(argument));
                continue;
            }
            self.given_to(of, &slots[slot], argument);
        }
        if let Some(extra) = extra {
            let message = format!(
                "{what} takes {}, and {placed} are written",
                counted(slots.len())
            );
            self.report(
                Found::error(Code::BadArguments, extra, message)
                    .hint(shown())
                    .about(About::within_alone(of)),
            );
        }
        if let Some((message, about)) = given.missing(callee, &what) {
            let found = Found::error(Code::BadArguments, span, message);
            self.report(found.hint(shown()).about(about));
        }
    }

    /// Whether a call is `min(a, b)` or `min(a, b, c)`: values that stand where one list
    /// is taken. Of two, the first may be a list all the same, so that is told once the
    /// kinds of both are known, or at the end of this look where no other follows it.
    pub(super) fn values_for_one_list(
        &mut self,
        function: &Function,
        arguments: &'a [Argument],
    ) -> bool {
        let Some(which) = function.of_one_list else {
            return false;
        };
        let values = arguments.iter().map(|argument| match &argument.value {
            Given::Value(value) if argument.name.is_none() => Some(value),
            _ => None,
        });
        let Some(values) = values.collect::<Option<Vec<&'a Value>>>() else {
            return false;
        };
        let (Some(first), Some(last)) = (values.first(), values.last()) else {
            return false;
        };
        let apart = match values.as_slice() {
            [first, by] => {
                written_kind(first).is_some_and(|kind| !matches!(kind, Kind::List | Kind::None))
                    || written_kind(by).is_some_and(|kind| !matches!(kind, Kind::Text | Kind::None))
            }
            values => values.len() > 2,
        };
        if !apart {
            return false;
        }
        for value in &values {
            self.value(value);
        }
        let span = first.span.to(last.span);
        let no_list = values.len() > 2
            || written_kind(first).is_some_and(|kind| !matches!(kind, Kind::List | Kind::None));
        let found = functions::brackets_missing((function, which), span, self.source, no_list);
        if values.len() > 2 {
            self.report(found);
        } else {
            self.unbracketed.push(found);
        }
        true
    }

    /// One argument of a function, against the parameter that takes it.
    fn given_to(&mut self, of: &str, slot: &Slot<'_>, argument: &'a Argument) {
        let what = Spot::Named(of);
        let at = Spot::Of(slot.name, &what);
        match (&argument.value, slot.takes) {
            (Given::Function { name, value }, takes) => {
                if takes != Takes::ValueOrFunction {
                    self.function_given(name.span.to(value.span), Some(&at.to_string()));
                }
                self.open_with(name, Local::Element);
                self.value(value);
                self.close();
            }
            (Given::Value(value), Takes::Pattern) => match &value.kind {
                ValueKind::Pattern(text) => self.pattern(text, value.span),
                ValueKind::Name(name) if self.pattern_named(name).is_some() => {}
                ValueKind::Text { text, .. } => {
                    let message =
                        format!("{at} is a pattern, which is written with `re` before its quotes");
                    let mut found =
                        Found::error(Code::BadArguments, value.span, message).about(at.about());
                    // A pattern keeps its backslashes, and a text in double quotes reads them.
                    if !text.contains('\\') && !value.span.of(self.source).contains('\\') {
                        found = found.fix(format!("re{}", value.span.of(self.source)));
                    }
                    self.report(found);
                }
                _ => {
                    self.value(value);
                    let message = format!(
                        "{at} is a pattern, and this is none: `re\"…\"`, or the name that a `let` of the file gives one"
                    );
                    let hint = "every pattern of a file is known when the file is read, so none is computed";
                    let found = Found::error(Code::BadArguments, value.span, message);
                    self.report(found.hint(hint).about(at.about()));
                }
            },
            (Given::Value(value), takes) => {
                let before = self.found.len();
                self.value(value);
                // The name of a function in the place of `x => VALUE`: what is meant is
                // the call for each element.
                if takes == Takes::ValueOrFunction
                    && let ValueKind::Name(name) = &value.kind
                    && self.names_function(name)
                    && self.found.len() > before
                    && let Some(found) = self.found.last_mut()
                {
                    found.fix = Some(format!("x => {}(x)", name.text()));
                }
                if let Some(schema) = &slot.schema {
                    self.fits(value, schema, &at);
                }
                if let (Some(least), Some(Data::Int(given))) = (slot.least, written_number(value))
                    && given < least.number
                {
                    let message = format!("{}, and this is {given}", least.why);
                    let mut found = Found::error(Code::BadArguments, value.span, message)
                        .hint(least.hint)
                        .about(at.at_least(least.number));
                    if least.is_off_by_one && given == least.number - 1 {
                        found = found.fix(least.number.to_string());
                    }
                    self.report(found);
                }
                // A function of the language: the kind of a value that is written
                // shows in the text. One that may be left out takes `none` as well.
                if let (Some(kinds), Some(kind)) = (slot.kinds, written_kind(value))
                    && !kinds.has(kind)
                    && (slot.needed || kind != Kind::None)
                {
                    let taken = match takes {
                        Takes::ValueOrFunction if slot.name == "by" => {
                            "the name of a field, as a text, or a function".to_owned()
                        }
                        Takes::ValueOrFunction => format!("{kinds} or a function"),
                        _ => kinds.to_string(),
                    };
                    let message =
                        format!("{at} takes {taken}, and this is {}", kind.with_article());
                    let mut found = Found::error(Code::BadArguments, value.span, message)
                        .about(at.takes(kinds, KindSet::one(kind)));
                    if let Some(hint) = functions::hint_of(of, slot.name, kinds, KindSet::one(kind))
                    {
                        found = found.hint(hint);
                    }
                    self.report(found);
                }
            }
        }
    }

    /// Arguments that are taken by their names, with one that may stand first without
    /// its name: those of an action and of an answer.
    pub(super) fn by_name(&mut self, taker: &Taker<'_>, written: &Written<'a, '_>) {
        let (what, callee) = (taker.what, taker.callee);
        let slots = &callee.slots;
        let mut given = Taken::default();
        // What is given by its name is known before the value that stands first is
        // looked at: that value may be meant for the one parameter that is still needed.
        let mut twice: HashSet<usize> = HashSet::default();
        let mut others: HashSet<&str> = HashSet::default();
        for (name, _) in written.named {
            let new = match callee.position(&name.text) {
                Some(slot) => given.give(callee, slot),
                None => others.insert(&name.text),
            };
            if !new {
                twice.insert(std::ptr::from_ref(*name).addr());
            }
        }
        if let Some(value) = written.main {
            self.value(value);
            match taker.main.and_then(|main| callee.position(main)) {
                Some(slot) if !given.give(callee, slot) => {
                    let at = Spot::Of(slots[slot].name, &what);
                    let message =
                        format!("{at} is given twice: first without its name, and by its name");
                    self.report(
                        Found::error(Code::BadArguments, value.span, message)
                            .hint(taker.shown())
                            .about(at.is(Why::Twice)),
                    );
                }
                Some(slot) => self.fits_slot(value, &slots[slot], taker),
                None => {
                    let message = if slots.is_empty() && taker.closed {
                        format!("{what} takes no argument")
                    } else {
                        format!("{what} takes its arguments by their names, and none without one")
                    };
                    let mut found = Found::error(Code::BadArguments, value.span, message)
                        .hint(taker.shown())
                        .about(About::within_alone(what.root()));
                    // Where one parameter alone is still needed, the value is meant for it.
                    let free = (0..slots.len()).filter(|slot| !given.slots.contains(slot));
                    let needed: Vec<usize> = free.filter(|&slot| slots[slot].needed).collect();
                    if let [slot] = needed.as_slice() {
                        given.give(callee, *slot);
                        let name = slots[*slot].name;
                        found = found.fix(format!("{name}={}", value.span.of(self.source)));
                    }
                    self.report(found);
                }
            }
        }
        for (name, value) in written.named {
            self.value(value);
            if twice.contains(&std::ptr::from_ref(*name).addr()) {
                let at = Spot::Of(&name.text, &what);
                let message = format!("{at} is given twice");
                self.report(
                    Found::error(Code::BadArguments, name.span, message).about(at.is(Why::Twice)),
                );
                continue;
            }
            match callee.position(&name.text) {
                Some(slot) => self.fits_slot(value, &slots[slot], taker),
                None if taker.closed => {
                    let near = nearest_within(
                        &name.text,
                        slots.iter().map(|slot| slot.name),
                        &mut self.near,
                    );
                    let message = format!("{what} has no parameter `{}`", name.text);
                    let found = Found::error(Code::BadArguments, name.span, message)
                        .about(Spot::Of(&name.text, &what).is(Why::Unknown));
                    self.report(found.hint(taker.shown()).nearest(near));
                }
                None => {}
            }
        }
        self.unnamed(taker, written, &mut given);
        if let Some((message, about)) = given.missing(callee, &what) {
            let found = Found::error(Code::BadArguments, written.at, message);
            self.report(found.hint(taker.shown()).about(about));
        }
    }

    /// A written value against the parameter of an action or of an answer. Where the
    /// parameter is one of an action of the file that names no type, the finding says
    /// how the head names one.
    fn fits_slot(&mut self, value: &'a Value, slot: &Slot<'_>, taker: &Taker<'_>) {
        let Some(schema) = &slot.schema else { return };
        let before = self.found.len();
        self.fits(value, schema, &Spot::Of(slot.name, &taker.what));
        if slot.untyped {
            self.without_a_type(value, slot, taker.name, before);
        }
    }

    /// A value that is given for a parameter of the action `of` without a type, for which
    /// what was found after there were `before` is told. Of an action of the file it waits
    /// for what the others give: see [`crate::untyped`].
    fn without_a_type(&mut self, value: &Value, slot: &Slot<'_>, of: &str, before: usize) {
        let refused = self.found.len() > before;
        if refused {
            self.names_its_type(value, slot.name, of);
        }
        let kind = written_kind(value).filter(|kind| *kind != Kind::None);
        let (Some(name), Some(kind)) = (slot.at, kind) else {
            return;
        };
        if refused {
            for found in self.found.take_after(before) {
                self.untyped.refused(name, Some(kind), found);
            }
        } else {
            self.untyped.given(name, Some(kind));
        }
    }

    /// Puts to the last finding how the head of the action `of` names the type that a
    /// written value for its parameter has.
    fn names_its_type(&mut self, value: &Value, param: &str, of: &str) {
        let Some((_, written)) = written(value) else {
            return;
        };
        // `an int` is of the type `int`, and so is each of the others.
        let kind = match written.split_once(' ') {
            Some((_, kind)) if kind != "text" => kind,
            _ => return,
        };
        let hint = format!(
            "a parameter of an action that names no type is a text: `{param}: {kind}` in the head of `{of}` takes {written}"
        );
        if let Some(last) = self.found.last_mut() {
            last.hint = Some(hint);
        }
    }

    /// The values that stand after the first without a name. The grammar has none, and
    /// the finding carries the fix where what is used tells which parameters are meant:
    /// the next ones of an action of the file, or those that a pack's action still needs.
    fn unnamed(&mut self, taker: &Taker<'_>, written: &Written<'a, '_>, given: &mut Taken) {
        let (Some(first), Some(last)) = (written.unnamed.first(), written.unnamed.last()) else {
            return;
        };
        for value in written.unnamed {
            self.value(value);
        }
        let span = first.span.to(last.span);
        let callee = taker.callee;
        let slots = &callee.slots;
        let count = written.unnamed.len();
        let mut meant: Vec<usize> = (0..slots.len())
            .filter(|slot| !given.slots.contains(slot))
            .collect();
        let meant = if taker.of_file {
            // The parameters of a head have an order, and the values follow it.
            (meant.len() >= count).then(|| meant[..count].to_vec())
        } else {
            meant.retain(|&slot| slots[slot].needed);
            (meant.len() == count).then_some(meant)
        };
        // In a step the arguments stand beside one another, and in brackets with commas.
        let between = if written.step { " " } else { ", " };
        let fix = meant.map(|meant| {
            let parts: Vec<String> = meant
                .iter()
                .zip(written.unnamed)
                .map(|(&slot, value)| {
                    given.give(callee, slot);
                    format!("{}={}", slots[slot].name, value.span.of(self.source))
                })
                .collect();
            parts.join(between)
        });
        if written.step {
            // The finding of the grammar stands at these values.
            let found = self
                .found
                .iter_mut()
                .find(|found| found.span == span && found.code == Code::Syntax);
            if let (Some(found), Some(fix)) = (found, fix) {
                found.fix = Some(fix);
                found.hint = Some(taker.shown());
            }
            return;
        }
        let message = format!(
            "{} takes one argument without its name, first, and the others as NAME=VALUE",
            taker.what
        );
        let mut found = Found::error(Code::BadArguments, span, message)
            .hint(taker.shown())
            .about(About::within_alone(taker.what.root()));
        if let Some(fix) = fix {
            found = found.fix(fix);
        }
        self.report(found);
    }

    /// What is known of an address before anything is computed: of a text all, and of one that
    /// is put together what stands before its first part that is computed. A place that names its
    /// hosts is held to them, and at any other what can be no address is a warning: a pack may
    /// take one of another scheme.
    fn address(&mut self, value: &Value, schema: &Schema, at: &Spot<'_>) {
        let mut text = String::new();
        let whole = written_start(value, &mut text);
        let Some(hosts) = schema.hosts() else {
            if let Some((why, hint)) = hosts::mistaken(&text, whole) {
                let message = no_address_said(at, why);
                let found = Found::warning(Code::BadUri, value.span, message);
                self.report(found.hint(hint).about(at.about()));
            }
            return;
        };
        let found = match hosts::read(&text, whole) {
            Known::Address(address) if hosts.takes(&address) => return,
            Known::Address(address) => {
                let message = hosts.refusal(&address);
                let found = Found::error(Code::NotHere, value.span, message);
                found.hint(hosts.shown())
            }
            Known::Wrong(wrong) => {
                let message = no_address_said(at, wrong.said());
                let found = Found::error(Code::BadArguments, value.span, message);
                found.hint(wrong.hint())
            }
            Known::Open => return,
        };
        self.report(found.about(at.about()));
    }

    /// Whether a value that is written fits what takes it. A value that is computed
    /// is checked at use.
    pub(super) fn fits(&mut self, value: &'a Value, schema: &Schema, at: &Spot<'_>) {
        if schema.fits_nothing() {
            return;
        }
        let Some((kinds, written)) = written(value) else {
            if schema.is_address() {
                self.address(value, schema, at);
            }
            return;
        };
        if !schema.kinds.meets(kinds) {
            let message = format!("{at} takes {}, and this is {written}", taken(schema.kinds));
            let about = at.takes(kinds_taken(schema.kinds), kinds_taken(kinds));
            let mut found = Found::error(Code::BadArguments, value.span, message).about(about);
            if let Spot::Of(param, Spot::Named(action)) = at
                && let Mounted::Here(action) = self.host.action(action)
            {
                found.hint = self.host.takes_instead(action, param, kinds_taken(kinds));
            }
            self.report(found);
            return;
        }
        if let Some(values) = &schema.one_of
            && let Some(json) = as_json(value)
            && !Data::of_json(&json, &mut Work::new(None, Limits::default()))
                .is_ok_and(|given| values.has(&given))
        {
            let message = format!(
                "{at} is {}, and this is {}",
                values.shown(),
                shown_value(&json)
            );
            let texts = values.iter().filter_map(|value| match value {
                Json::Text(text) => Some(text.as_str()),
                _ => None,
            });
            let near = match &json {
                Json::Text(text) => nearest_within(text, texts, &mut self.near),
                _ => Vec::new(),
            };
            self.report(
                Found::error(Code::BadArguments, value.span, message)
                    .nearest(near)
                    .about(at.one_of(values)),
            );
            return;
        }
        if let Some(range) = &schema.numbers
            && let Some(number) = written_number(value)
            && range.leaves_out(&number)
        {
            let shown = value.span.of(self.source);
            let message = format!("{at} {}", range.said_of(&number, shown));
            let about = at.range(range, number.kind());
            self.report(Found::error(Code::BadArguments, value.span, message).about(about));
            return;
        }
        if schema.is_address() {
            self.address(value, schema, at);
            return;
        }
        match &value.kind {
            ValueKind::List(elements) => {
                if let Some(range) = &schema.elements
                    && range.leaves_out_count(elements.len())
                {
                    let message = format!("{at} {}", range.said_of_count(elements.len()));
                    let found = Found::error(Code::BadArguments, value.span, message);
                    self.report(found.about(at.count(range)));
                }
                if let Some(items) = &schema.items {
                    for element in elements {
                        self.fits(element, items, &Spot::Element(at));
                    }
                }
            }
            ValueKind::Record(fields) if schema.closed || !schema.properties.is_empty() => {
                let mut whole = true;
                let mut names: HashSet<&str> = HashSet::default();
                for field in fields {
                    let (Key::Word(name) | Key::Text(name)) = &field.key else {
                        whole = false;
                        continue;
                    };
                    names.insert(&name.text);
                    match schema.property(&name.text) {
                        Some(property) => {
                            self.fits(&field.value, property, &Spot::Of(&name.text, at));
                        }
                        None if schema.closed => {
                            let known = schema.properties.iter().map(|(name, _)| &**name);
                            let near = nearest_within(&name.text, known, &mut self.near);
                            let message = format!("{at} has no field `{}`", name.text);
                            let about = Spot::Of(&name.text, at).is(Why::Unknown);
                            let found = Found::error(Code::BadArguments, name.span, message);
                            self.report(found.nearest(near).about(about));
                        }
                        None => {}
                    }
                }
                // A key that is computed may be any of them.
                let missing: Vec<&String> = schema
                    .required
                    .iter()
                    .filter(|name| whole && !names.contains(name.as_str()))
                    .collect();
                if let Some(first) = missing.first() {
                    let listing: Vec<String> =
                        missing.iter().map(|name| format!("`{name}`")).collect();
                    let message = format!("{at} needs the field {}", listed(&listing, "and"));
                    let about = Spot::Of(first, at).is(Why::Missing);
                    self.report(Found::error(Code::BadArguments, value.span, message).about(about));
                }
            }
            _ => {}
        }
    }
}

/// So many arguments, as a message counts them.
pub(crate) fn counted(count: usize) -> String {
    match count {
        0 => "no argument".to_owned(),
        1 => "1 argument".to_owned(),
        _ => format!("{count} arguments"),
    }
}

/// The kind of a value that shows in the text, as a schema of JSON has it, and how a
/// message names it.
fn written(value: &Value) -> Option<(Kinds, &'static str)> {
    Some(match &value.kind {
        ValueKind::None => (Kinds::NULL, "none"),
        ValueKind::Bool(_) | ValueKind::Not { .. } | ValueKind::Test { .. } => {
            (Kinds::BOOLEAN, "a bool")
        }
        ValueKind::Int(_) => (Kinds::INTEGER, "an int"),
        ValueKind::Num(_) => (Kinds::FRACTION, "a num"),
        ValueKind::Duration(..) => (Kinds::DURATION, "a duration"),
        ValueKind::Text { .. } | ValueKind::TextWith(_) => (Kinds::TEXT, "a text"),
        ValueKind::Bytes(_) => (Kinds::BYTES, "bytes"),
        ValueKind::Build(build) if build.key.is_some() => (Kinds::OBJECT, "a record"),
        ValueKind::List(_) | ValueKind::Build(_) => (Kinds::ARRAY, "a list"),
        ValueKind::Record(_) => (Kinds::OBJECT, "a record"),
        ValueKind::Negative(inside) => match inside.kind {
            ValueKind::Int(_) => (Kinds::INTEGER, "an int"),
            ValueKind::Num(_) => (Kinds::FRACTION, "a num"),
            ValueKind::Duration(..) => (Kinds::DURATION, "a duration"),
            _ => return None,
        },
        ValueKind::Search(search) => match search.quantity {
            Quantity::Any | Quantity::All => (Kinds::BOOLEAN, "a bool"),
            Quantity::Count => (Kinds::INTEGER, "an int"),
            Quantity::First => return None,
        },
        _ => return None,
    })
}

/// Puts to `start` what is known of a text before anything is computed: its beginning up to the
/// first part that is. Whether that is the whole text.
fn written_start(value: &Value, start: &mut String) -> bool {
    match &value.kind {
        ValueKind::Text { text, .. } => {
            start.push_str(text);
            true
        }
        ValueKind::TextWith(parts) => parts.iter().all(|part| match part {
            TextPart::Text(text) | TextPart::Aligns(text) => {
                start.push_str(text);
                true
            }
            TextPart::Value(value) => written_start(value, start),
        }),
        // `+` alone puts texts together.
        ValueKind::Chain { first, rest } => {
            let adds = |(operator, _): &(Operator, Value)| *operator == Operator::Add;
            rest.iter().all(adds)
                && written_start(first, start)
                && rest.iter().all(|(_, value)| written_start(value, start))
        }
        _ => false,
    }
}

/// A number or a duration, where one is written, also one below zero.
fn written_number(value: &Value) -> Option<Data> {
    match &value.kind {
        ValueKind::Int(int) => Some(Data::Int(*int)),
        ValueKind::Num(num) => Some(Data::Num(*num)),
        ValueKind::Duration(duration) => Some(Data::Duration(*duration)),
        ValueKind::Negative(inside) => negative(&written_number(inside)?).ok(),
        _ => None,
    }
}

/// The kind of a value, where it shows in the text.
fn written_kind(value: &Value) -> Option<Kind> {
    Some(match &value.kind {
        ValueKind::None => Kind::None,
        ValueKind::Bool(_) | ValueKind::Not { .. } | ValueKind::Test { .. } => Kind::Bool,
        ValueKind::Int(_) => Kind::Int,
        ValueKind::Num(_) => Kind::Num,
        ValueKind::Duration(..) => Kind::Duration,
        ValueKind::Text { .. } | ValueKind::TextWith(_) => Kind::Text,
        ValueKind::Bytes(_) => Kind::Bytes,
        ValueKind::Build(build) if build.key.is_some() => Kind::Record,
        ValueKind::List(_) | ValueKind::Build(_) => Kind::List,
        ValueKind::Record(_) => Kind::Record,
        ValueKind::Negative(inside) => match inside.kind {
            ValueKind::Int(_) => Kind::Int,
            ValueKind::Num(_) => Kind::Num,
            ValueKind::Duration(..) => Kind::Duration,
            _ => return None,
        },
        ValueKind::Search(search) => match search.quantity {
            Quantity::Any | Quantity::All => Kind::Bool,
            Quantity::Count => Kind::Int,
            Quantity::First => return None,
        },
        _ => return None,
    })
}

/// A written value as JSON, where it is one that an `enum` of a schema may list.
fn as_json(value: &Value) -> Option<Json> {
    Some(match &value.kind {
        ValueKind::None => Json::Null,
        ValueKind::Bool(value) => Json::Bool(*value),
        ValueKind::Text { text, .. } => Json::Text(text.to_string()),
        _ => match written_number(value)? {
            Data::Int(int) => Json::Int(int),
            Data::Num(num) => Json::Num(num.get()),
            _ => return None,
        },
    })
}

/// A value of a schema as the language writes it.
fn shown_value(value: &Json) -> String {
    match value {
        Json::Null => "none".to_owned(),
        other => {
            let mut out = String::new();
            other.write(&mut out);
            out
        }
    }
}

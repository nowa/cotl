//! A comparison that never holds (RFC 0017, "The language: kinds known ahead").
//!
//! `file.stat(p).kind == "folder"` passes over every folder without a word where the pack
//! gives `"dir"`. So a value that is written, in a comparison, is held against the type of
//! the other side: the one that a pack or a head writes, and the names that `kind` gives.
//!
//! The type of a value is looked for where the value comes from, and only where a written
//! value stands against it: most values of a file are compared with nothing. What is not
//! followed has no type here, and nothing is told of it. A name that is given a value in
//! two places is not followed, nor is what a function or an action does in steps.

use super::{BYTES, DURATION, INT, LIST, Look, NONE, NUMBER, TEXT, kinds_of, written_text};
use crate::finding::{Code, Found};
use crate::flow::{Var, Write};
use crate::form::{At, Body, Callee, Form, Node, Rule};
use crate::functions::{FUNCTIONS, KindSet};
use crate::host::{Mounted, nearest_within};
use crate::json::Json;
use crate::names::NEAR_WORK;
use crate::one_of::{OneOf, listed};
use crate::ops;
use crate::pack::Schema;
use crate::span::Span;
use crate::tree::Quantity;
use crate::value::{Kind, Value};

/// How many nodes, names and events are gone through for the type of one value.
const MOST: usize = 64;
/// The most bytes of a written text whose bytes a hint writes.
const SHORT: usize = 16;
/// The work of a look at one of the values that a type names, against [`NEAR_WORK`]. A head
/// may name as many as its text has room for, and a file compare as often: past the bound
/// nothing is told.
const EACH: u64 = 16;

/// What says which values something may have.
#[derive(Clone, Copy)]
enum Type<'t> {
    /// A type that a pack or a head writes.
    Of(&'t Schema),
    /// A list of which only the type of the elements is known.
    ListOf(&'t Schema),
    /// The name of a kind, as the function `kind` gives it.
    KindName,
    /// The record `event` of this rule.
    Event(&'t Rule),
}

/// The type of a value, and whether the value is there for certain, as far as the type
/// says so: a fact, or a field that its pack requires.
#[derive(Clone, Copy)]
pub(super) struct Known<'t> {
    of: Type<'t>,
    certain: bool,
}

impl<'t> Known<'t> {
    const fn of(of: Type<'t>) -> Self {
        Self { of, certain: false }
    }

    /// An element of a list. A text has places too, and gives texts there.
    fn element(self) -> Option<Self> {
        match self.of {
            Type::ListOf(of) => Some(Self::of(Type::Of(of))),
            Type::Of(schema) if only_a_list(schema) => {
                Some(Self::of(Type::Of(schema.items.as_deref()?)))
            }
            _ => None,
        }
    }

    /// A list of other elements of the same type, as `sort` gives one.
    fn same_elements(self) -> Option<Self> {
        match self.element()?.of {
            Type::Of(of) => Some(Self::of(Type::ListOf(of))),
            _ => None,
        }
    }

    /// One or the other of two values. It has a type here where both have the same.
    fn or(self, other: Self) -> Option<Self> {
        let same = match (self.of, other.of) {
            (Type::Of(one), Type::Of(other)) | (Type::ListOf(one), Type::ListOf(other)) => {
                std::ptr::eq(one, other)
            }
            (Type::KindName, Type::KindName) => true,
            (Type::Event(one), Type::Event(other)) => std::ptr::eq(one, other),
            _ => false,
        };
        same.then_some(Self {
            certain: self.certain && other.certain,
            ..self
        })
    }

    /// What says that the value is never equal to a written one, or nothing.
    /// `left` is the work that is left for going through the values that types name.
    pub(super) fn never(self, value: &Value, left: &mut u64) -> Option<Never<'t>> {
        match self.of {
            Type::Of(schema) => {
                if matches!(value, Value::None) {
                    let certain = self.certain && !kinds_of(schema.kinds).has(Kind::None);
                    return certain.then_some(Never::IsThere);
                }
                if schema.fits_nothing() {
                    return None;
                }
                if let Some(values) = &schema.one_of {
                    *left = left.checked_sub(EACH * (1 + values.len() as u64))?;
                    return (!values.has(value)).then_some(Never::OneOf(values));
                }
                let mut kinds = kinds_of(schema.kinds).without(NONE);
                // A text that is a time comes as a time.
                if schema.is_time() {
                    kinds = kinds.without(TEXT);
                }
                let may = match value {
                    Value::Int(_) => kinds.meets(NUMBER),
                    // Numbers are equal by their size: `3.0` is an int's value as well.
                    Value::Num(num) => {
                        kinds.has(Kind::Num) || kinds.has(Kind::Int) && num.get().fract() == 0.0
                    }
                    other => kinds.has(other.kind()),
                };
                (!may).then_some(Never::Kinds(kinds))
            }
            Type::KindName => {
                let may = match value {
                    Value::None => true,
                    Value::Text(text) => {
                        Kind::ALL.iter().any(|kind| kind.as_str() == text.as_str())
                    }
                    _ => false,
                };
                (!may).then_some(Never::KindName)
            }
            Type::ListOf(_) | Type::Event(_) => None,
        }
    }
}

/// Whether a value of the type is a list, or `none`, and nothing else.
fn only_a_list(schema: &Schema) -> bool {
    kinds_of(schema.kinds).without(NONE) == LIST
}

/// Why two sides are never equal: what the side is that is not written.
pub(super) enum Never<'t> {
    /// One of these values.
    OneOf(&'t OneOf),
    /// The name of a kind.
    KindName,
    /// A value of these kinds.
    Kinds(KindSet),
    /// A value that is there, where `none` is written.
    IsThere,
}

/// Where the written value stands.
#[derive(Clone, Copy)]
pub(super) enum Stands {
    /// On a side of `==` and `!=`.
    Beside,
    /// Among the elements that are written after `in`.
    Among,
    /// Before `in`.
    Before,
    /// As the `what` of `find` in a list.
    Sought,
    /// In a part of a `match`.
    Part,
}

/// Where the names of a unit are written, and the rules by the parameter that has their event.
pub(super) struct Origins {
    /// For each name, the number of what is written into it, among all writings.
    pub(super) once: Vec<Once>,
}

/// What is written into a name.
#[derive(Clone, Copy)]
pub(super) enum Once {
    Nothing,
    This(u32),
    /// The event of a rule, by its number.
    Event(u32),
    /// More than one thing.
    Twice,
}

/// The work that is left for the values that types name, of all comparisons of a file.
pub(super) struct Left(pub(super) u64);

impl Default for Left {
    fn default() -> Self {
        Self(NEAR_WORK)
    }
}

impl<'l> Look<'l, '_, '_> {
    /// `left == right`, and `!=`.
    pub(super) fn equal(&mut self, left: At, right: At, negated: bool) {
        self.signature(left, right, if negated { "!=" } else { "==" });
        if self.bytes_beside(
            left,
            self.kinds(left),
            right,
            self.kinds(right),
            Stands::Beside,
            negated,
        ) {
            return;
        }
        for (one, other) in [(left, right), (right, left)] {
            let Some(value) = self.written(one) else {
                continue;
            };
            if self.written(other).is_some() {
                return;
            }
            let known = self.origin(other);
            if let Some(never) = known.and_then(|known| known.never(&value, &mut self.never.0)) {
                let span = self.span(one);
                self.never_equal(span, &value, &never, Stands::Beside, negated);
            }
        }
    }

    /// `left in right`, and `not in`.
    pub(super) fn within(&mut self, left: At, right: At, negated: bool) {
        self.signature(left, right, if negated { "not in" } else { "in" });
        let (list, element) = (self.kinds(right), self.element(right).kinds);
        if list.without(NONE) == LIST
            && self.bytes_beside(
                left,
                self.kinds(left),
                right,
                element,
                Stands::Before,
                negated,
            )
        {
            return;
        }
        let form = self.form;
        let before = self.written(left);
        if let Node::List(elements) = &form.nodes[right as usize] {
            if before.is_some() {
                return;
            }
            let written = |look: &Self, at: At| look.written(at).map(|value| (at, value));
            let mut elements = elements
                .iter()
                .filter_map(|at| written(self, *at))
                .peekable();
            if elements.peek().is_none() {
                return;
            }
            let elements: Vec<(At, Value)> = elements.collect();
            let Some(known) = self.origin(left) else {
                return;
            };
            for (at, value) in elements {
                if let Some(never) = known.never(&value, &mut self.never.0) {
                    let span = self.span(at);
                    self.never_equal(span, &value, &never, Stands::Among, negated);
                }
            }
        } else if let Some(value) = before {
            // A text is asked for a part of it, and a record for a name.
            self.no_element(left, &value, right, Stands::Before, negated);
        }
    }

    /// `find(list, what)`, which looks for an element as `what in list` does. Of a list that is
    /// written no type says what its elements are, so nothing is told of them: they have their
    /// places whether they are found or not.
    pub(super) fn sought_in_list(&mut self, what: At, list: At) {
        let (kinds, element) = (self.kinds(what), self.element(list).kinds);
        if !self.bytes_beside(what, kinds, list, element, Stands::Sought, false)
            && let Some(value) = self.written(what)
        {
            self.no_element(what, &value, list, Stands::Sought, false);
        }
    }

    /// Tells of a written value that no element of a list can be equal to.
    fn no_element(&mut self, at: At, value: &Value, list: At, stands: Stands, negated: bool) {
        let element = self.origin(list).and_then(Known::element);
        if let Some(never) = element.and_then(|known| known.never(value, &mut self.never.0)) {
            let span = self.span(at);
            self.never_equal(span, value, &never, stands, negated);
        }
    }

    /// Whether one side is bytes and the other is known to be something else, however the two
    /// are written, which is told. What may be `none` on both sides may be equal so.
    fn bytes_beside(
        &mut self,
        left: At,
        one: KindSet,
        right: At,
        other: KindSet,
        stands: Stands,
        negated: bool,
    ) -> bool {
        let no_bytes =
            |kinds: KindSet| kinds.without(NONE) != KindSet::EMPTY && !kinds.has(Kind::Bytes);
        let bytes = |kinds: KindSet| kinds.without(NONE) == BYTES;
        if one.meets(other) || !(bytes(one) && no_bytes(other) || bytes(other) && no_bytes(one)) {
            return false;
        }
        let holds = match (stands, negated) {
            (Stands::Beside, false) => "`==` never holds here",
            (Stands::Beside, true) => "`!=` always holds here",
            (Stands::Sought, _) => "`find` finds nothing here",
            (_, false) => "`in` never holds here",
            (_, true) => "`not in` always holds here",
        };
        let among = if matches!(stands, Stands::Beside) {
            "the other side"
        } else {
            "an element of the list"
        };
        let (one, other) = (one.without(NONE), other.without(NONE));
        let message = format!("{holds}: one side is {one}, and {among} is {other}");
        // What is no bytes is what may be written in another way.
        let at = if one == BYTES { right } else { left };
        let digits = "`hex.encode(b)` gives the hexadecimal digits of bytes";
        let hint = match self.written_as_bytes(at) {
            Some(written) => Some(format!("{written}; {digits}")),
            None if other.meets(TEXT) || one.meets(TEXT) => Some(format!(
                "{digits} as a text, and `utf8.encode(t)` the bytes of a text"
            )),
            None => None,
        };
        let span = self.span(at);
        let found = Found::warning(Code::NeverEqual, span, message);
        self.tell_once(match hint {
            Some(hint) => found.hint(hint),
            None => found,
        });
        true
    }

    /// How the bytes of a short text that is written here are written.
    pub(super) fn written_as_bytes(&self, at: At) -> Option<String> {
        let text = written_text(self.form, at).filter(|text| text.len() <= SHORT)?;
        let mut said = String::from("the bytes of the text are ");
        ops::write(&Value::bytes(text.as_bytes()), &mut said);
        said.push_str(", or utf8.encode(");
        ops::write(&Value::text(text), &mut said);
        said.push(')');
        Some(said)
    }

    /// Tells of a signature that is compared by an operator: that stops at the first
    /// difference, and whoever sends one guess after another sees by the time how far it went.
    pub(super) fn signature(&mut self, left: At, right: At, operator: &str) {
        if !*self.signs.get_or_init(|| {
            let signs = |node| signs(self.form, node).is_some();
            !self.forms.is_empty() || self.form.nodes.iter().any(signs)
        }) {
            return;
        }
        let signed = |at: At| Some((at, self.signed_by(at)?));
        let Some((at, by)) = [left, right].into_iter().find_map(signed) else {
            return;
        };
        let message = format!(
            "a signature of `{by}` is compared with `{operator}`, which takes longer the more of a guess is right"
        );
        let hint = "`hash.same(a, b)` compares bytes in a time that says nothing of them: `hex.decode(strip_prefix(header, \"sha256=\"))` gives those of a header that begins so";
        let span = self.span(at);
        self.tell_once(Found::warning(Code::ComparedSignature, span, message).hint(hint));
    }

    /// What signed, where a value comes from a signature: by names, by an encoding, by `+` and
    /// in an `f"…"`.
    fn signed_by(&self, at: At) -> Option<&'static str> {
        let mut open = vec![(self.form, at)];
        for _ in 0..MOST {
            let (form, at) = open.pop()?;
            let own = std::ptr::eq(form, self.form);
            let node = &form.nodes[at as usize];
            if let Some(by) = signs(form, node) {
                return Some(by);
            }
            match node {
                Node::Slot(slot) if own => {
                    let once = self.flow.name(at, *slot);
                    let once = once.map(|name| self.origins().once[name as usize]);
                    if let Some(Once::This(written)) = once
                        && let Write::Value(value) = self.flow.written[written as usize].write
                    {
                        open.push((form, value));
                    }
                }
                Node::FileLet { form: of, number } => {
                    let of = self.file_of(*of);
                    let row = of.and_then(|of| Some((of, of.lets.get(*number as usize)?)));
                    open.extend(row.map(|(of, (_, row))| (of, row.value)));
                }
                Node::CallFile {
                    form: of, function, ..
                } => {
                    let of = self.file_of(*of);
                    let body = of.and_then(|of| Some((of, of.functions.get(*function as usize)?)));
                    if let Some((of, function)) = body
                        && let Body::Value(value) = function.body
                    {
                        open.push((of, value));
                    }
                }
                Node::Call { function, args, .. }
                    if matches!(
                        FUNCTIONS[*function as usize].name,
                        "hex.encode" | "base64.encode" | "lower" | "upper" | "slice" | "bytes.part"
                    ) =>
                {
                    open.extend(args.first().map(|at| (form, *at)));
                }
                Node::Arithmetic { left, right, .. }
                | Node::Default {
                    first: left,
                    second: right,
                    ..
                } => open.extend([(form, *right), (form, *left)]),
                Node::If {
                    then, otherwise, ..
                } => open.extend([(form, *otherwise), (form, *then)]),
                Node::Let { then, .. } => open.push((form, *then)),
                Node::TextWith(parts) => {
                    open.extend(
                        parts
                            .iter()
                            .rev()
                            .filter_map(|part| Some((form, part.value()?))),
                    );
                }
                _ => {}
            }
        }
        None
    }

    /// A text, a number, a duration, a bool or `none` that is written.
    pub(super) fn written(&self, at: At) -> Option<Value> {
        let nodes = &self.form.nodes;
        match &nodes[at as usize] {
            // Bytes are looked at before, against whatever stands beside them.
            Node::Constant(Value::List(_) | Value::Record(_) | Value::Bytes(_)) => None,
            Node::Constant(value) => Some(value.clone()),
            Node::Negative(inside) => match &nodes[*inside as usize] {
                Node::Constant(value) => ops::negative(value).ok(),
                _ => None,
            },
            _ => None,
        }
    }

    pub(super) fn never_equal(
        &mut self,
        span: Span,
        value: &Value,
        never: &Never<'_>,
        stands: Stands,
        negated: bool,
    ) {
        let side = match (stands, negated) {
            (Stands::Beside, false) => "`==` never holds here: the other side",
            (Stands::Beside, true) => "`!=` always holds here: the other side",
            (Stands::Among, _) => "this element is never met: the value before `in`",
            (Stands::Before, false) => "`in` never holds here: an element of the list",
            (Stands::Before, true) => "`not in` always holds here: an element of the list",
            (Stands::Sought, _) => "`find` finds nothing here: an element of the list",
            (Stands::Part, _) => "this is never met here: the value of the `match`",
        };
        let message = match never {
            Never::IsThere => format!("{side} always has a value"),
            Never::Kinds(kinds) => {
                format!(
                    "{side} is {kinds}, and this is {}",
                    value.kind().with_article()
                )
            }
            Never::OneOf(values) => {
                format!("{side} is {}", values.shown())
            }
            Never::KindName => format!("{side} is {}", listed(Kind::ALL.len(), kind_names())),
        };
        let mut found = Found::warning(Code::NeverEqual, span, message);
        match (never, value) {
            (Never::OneOf(_) | Never::KindName, Value::Text(text)) => {
                let left = &mut self.never.0;
                let near = match never {
                    Never::OneOf(values) => {
                        let texts = values.iter().filter_map(|value| match value {
                            Json::Text(text) => Some(&**text),
                            _ => None,
                        });
                        nearest_within(text.as_str(), texts, left)
                    }
                    _ => {
                        let names = Kind::ALL.iter().map(|kind| kind.as_str());
                        nearest_within(text.as_str(), names, left)
                    }
                };
                if let Some(first) = near.first() {
                    let mut fix = String::new();
                    ops::write(&Value::text(first.as_str()), &mut fix);
                    found = found.fix(fix);
                }
                found = found.nearest(near);
            }
            (Never::Kinds(kinds), Value::Text(_)) if kinds.meets(NUMBER) => {
                found = found.hint("a number is written without quotes");
            }
            (Never::Kinds(kinds), Value::Text(_)) if *kinds == KindSet::one(Kind::Bool) => {
                found = found.hint("a bool is written `true` or `false`, without quotes");
            }
            (Never::Kinds(kinds), Value::Int(_) | Value::Num(_)) if *kinds == TEXT => {
                found =
                    found.hint("a text is written in quotes, and `int(t)` reads a number from one");
            }
            (Never::Kinds(kinds), Value::Int(_) | Value::Num(_)) if *kinds == DURATION => {
                found = found.hint("a duration is written with its unit, as `5s`, `200ms` or `2m`");
            }
            _ => {}
        }
        // The condition of a rule may be computed in several places, and is in the text once.
        self.tell_once(found);
    }

    /// The type of a value of the file, from where it comes.
    pub(super) fn origin(&self, at: At) -> Option<Known<'l>> {
        self.follow(self.form, at, &mut { MOST })
    }

    /// The file that a node names by the number of its form.
    fn file_of(&self, number: u32) -> Option<&'l Form> {
        if number == self.ahead.own {
            Some(self.form)
        } else {
            self.forms.get(number as usize)
        }
    }

    fn follow(&self, form: &'l Form, at: At, left: &mut usize) -> Option<Known<'l>> {
        *left = left.checked_sub(1)?;
        // The names of another file are not followed: what it gives is, as far as it has none.
        let own = std::ptr::eq(form, self.form);
        match &form.nodes[at as usize] {
            Node::Slot(slot) if own => self.of_name(self.flow.name(at, *slot)?, left),
            Node::FileLet { form, number } => {
                let form = self.file_of(*form)?;
                self.follow(form, form.lets.get(*number as usize)?.1.value, left)
            }
            Node::Fact { fact, .. } => {
                let fact = if own {
                    self.ahead.facts[*fact as usize]?
                } else {
                    let Mounted::Here(fact) = self.ahead.host?.fact(&form.facts[*fact as usize])
                    else {
                        return None;
                    };
                    fact
                };
                Some(Known {
                    of: Type::Of(&fact.kind),
                    certain: true,
                })
            }
            Node::Index { base, key } => {
                let base = self.follow(form, *base, left)?;
                match written_text(form, *key) {
                    Some(name) => self.field(base, name, left),
                    None if own && self.kinds(*key) == INT => base.element(),
                    None => None,
                }
            }
            Node::Default { first, second, .. } | Node::Or { first, second } => {
                let first = self.follow(form, *first, left)?;
                first.or(self.follow(form, *second, left)?)
            }
            Node::If {
                then, otherwise, ..
            } => {
                let then = self.follow(form, *then, left)?;
                then.or(self.follow(form, *otherwise, left)?)
            }
            Node::Let { then, .. } => self.follow(form, *then, left),
            Node::Search {
                quantity: Quantity::First,
                list,
                ..
            } => self.follow(form, *list, left)?.element(),
            Node::Build {
                key: None, value, ..
            } => match self.follow(form, *value, left)?.of {
                Type::Of(schema) => Some(Known::of(Type::ListOf(schema))),
                _ => None,
            },
            Node::Call { function, args, .. } => match FUNCTIONS[*function as usize].name {
                "kind" => Some(Known::of(Type::KindName)),
                "sort" | "reverse" | "unique" | "slice" | "random.order" => {
                    self.follow(form, *args.first()?, left)?.same_elements()
                }
                _ => None,
            },
            Node::CallFile { form, function, .. } => {
                let form = self.file_of(*form)?;
                match form.functions.get(*function as usize)?.body {
                    Body::Value(value) => self.follow(form, value, left),
                    Body::Steps(_) => None,
                }
            }
            _ => None,
        }
    }

    /// The type of what a name has, where one writing gives it: a `set` is another.
    fn of_name(&self, name: Var, left: &mut usize) -> Option<Known<'l>> {
        let written = match self.origins().once[name as usize] {
            Once::This(written) => written,
            Once::Event(rule) => {
                return Some(Known::of(Type::Event(&self.form.rules[rule as usize])));
            }
            Once::Nothing | Once::Twice => return None,
        };
        match self.flow.written[written as usize].write {
            Write::Value(value) => self.follow(self.form, value, left),
            Write::Element(list) | Write::Handed(list) => {
                self.follow(self.form, list, left)?.element()
            }
            Write::Stream(fact) => {
                let fact = self.ahead.facts[fact as usize]?;
                Some(Known::of(Type::Of(&fact.kind)))
            }
            Write::Param(param) => {
                let schema = param.schema.as_ref().filter(|_| !param.untyped)?;
                Some(Known::of(Type::Of(schema)))
            }
            Write::Gave(call) => {
                let Callee::OfPack { action, .. } = &call.action else {
                    return None;
                };
                let gives = &self.ahead.actions[*action as usize]?.gives;
                Some(Known::of(match call.each {
                    Some(_) => Type::ListOf(gives),
                    None => Type::Of(gives),
                }))
            }
            _ => None,
        }
    }

    /// The type of a field, where the type of the record names it. Each event of a rule must
    /// say the same of it.
    fn field(&self, of: Known<'l>, name: &str, left: &mut usize) -> Option<Known<'l>> {
        let member = |schema: &'l Schema| {
            let certain = schema.required.iter().any(|must| must == name);
            Some((schema.property(name)?, certain))
        };
        let (schema, certain) = match of.of {
            Type::Of(schema) => member(schema)?,
            Type::Event(rule) => {
                let mut same: Option<(&Schema, bool)> = None;
                for trigger in &rule.triggers {
                    *left = left.checked_sub(1)?;
                    let Mounted::Here(event) = self.ahead.host?.event(&trigger.event) else {
                        return None;
                    };
                    let (schema, certain) = member(&event.fields)?;
                    same = Some(match same {
                        None => (schema, certain),
                        Some((first, all)) if first == schema => (first, all && certain),
                        Some(_) => return None,
                    });
                }
                same?
            }
            Type::ListOf(_) | Type::KindName => return None,
        };
        Some(Known {
            of: Type::Of(schema),
            certain,
        })
    }

    pub(super) fn origins(&self) -> &Origins {
        self.origins.get_or_init(|| {
            let form: &'l Form = self.form;
            let mut once = vec![Once::Nothing; self.flow.count];
            for (at, written) in self.flow.written.iter().enumerate() {
                let once = &mut once[written.to as usize];
                *once = match *once {
                    Once::Nothing => Once::This(at as u32),
                    _ => Once::Twice,
                };
            }
            // The event is the first name of the condition of a rule, and of its steps.
            for (number, rule) in form.rules.iter().enumerate() {
                for action in rule.when.into_iter().chain([rule.then]) {
                    let action = &form.actions[action as usize];
                    if action.params.is_empty() {
                        continue;
                    }
                    if let Some(event) = self.flow.name_in(action.block, 0)
                        && let once @ Once::This(_) = &mut once[event as usize]
                    {
                        *once = Once::Event(number as u32);
                    }
                }
            }
            Origins { once }
        })
    }
}

/// The function that signs, and the fact of a host that signs a file as it does.
const SIGN: [&str; 2] = ["hash.hmac_sha256", "file.hmac_sha256"];

/// Which of the two that sign a node is a use of.
fn signs(form: &Form, node: &Node) -> Option<&'static str> {
    let name = match node {
        Node::Call { function, .. } => FUNCTIONS[*function as usize].name,
        Node::Fact { fact, .. } => &form.facts[*fact as usize],
        _ => return None,
    };
    SIGN.into_iter().find(|sign| *sign == name)
}

/// The names that `kind` gives.
fn kind_names() -> impl Iterator<Item = Value> {
    Kind::ALL.iter().map(|kind| Value::text(kind.as_str()))
}

#[cfg(test)]
mod tests;

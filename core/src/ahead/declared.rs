//! What is known of a value that a declared record reads (RFC 0017, "The language: kinds
//! known ahead"). The language makes such a value and no host, so its fields and their types
//! are certain, and a name that none of them has is a mistake wherever it is read.
//!
//! What is known is held in few bytes, since each value of a file has it: a [`Part`] is a
//! number in a table, [`Shapes`], that all the files of one load share, and a value has a few
//! of them. The table has the types that the files write and no others, so nothing in a loop
//! of a file makes it grow.

use std::cell::RefCell;
use std::rc::Rc;

use super::{LIST, Look, NONE, RECORD, Said, TEXT, Within, kinds_of, written_text};
use crate::about::{About, Spot};
use crate::failure::FailureCode;
use crate::finding::{Code, Found};
use crate::form::{At, FieldKey, Node};
use crate::functions::KindSet;
use crate::host::nearest_within;
use crate::names::records::no_field;
use crate::pack::Kinds;
use crate::reads::{Declaration, Field, Misfit, Of, Part as Way, Reads, json_has_none};
use crate::span::Span;
use crate::tables::{HashMap, HashSet};
use crate::token;
use crate::value::{Kind, Text, Value};

/// The kinds that JSON has, at any depth.
const JSON: KindSet = KindSet::ANY
    .without(KindSet::one(Kind::Time))
    .without(KindSet::one(Kind::Duration))
    .without(KindSet::one(Kind::Bytes));

/// The number of a [`Shape`], from 1. It is a small one, since each value of a file has three.
type Part = u16;

/// What came from `json.parse`, which is the first of every table.
const OF_JSON: Part = 1;

/// What a value may be that has parts, each by its number, in their order, with zeros behind
/// them. Of a value that may be one of more than these nothing is known.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Parts([Part; 3]);

impl Parts {
    /// How many are held apart.
    pub(super) const MOST: usize = 3;
    /// Of a value that has no parts.
    pub(super) const NONE: Self = Self([0; 3]);
    /// Of one of which nothing is known.
    pub(super) const ANY: Self = Self([Part::MAX; 3]);
    pub(super) const JSON: Self = Self::one(OF_JSON);

    const fn one(part: Part) -> Self {
        match part {
            Part::MAX => Self::ANY,
            _ => Self([part, 0, 0]),
        }
    }

    pub(super) const fn is_any(self) -> bool {
        self.0[0] == Part::MAX
    }

    fn all(self) -> impl Iterator<Item = Part> {
        self.0.into_iter().filter(|part| *part != 0)
    }

    /// The parts of a value that is one or the other.
    pub(super) fn or(self, other: Self) -> Self {
        if self == other || other == Self::NONE {
            return self;
        }
        if self.is_any() || other.is_any() {
            return Self::ANY;
        }
        other.all().fold(self, Self::with)
    }

    fn with(self, part: Part) -> Self {
        if self.is_any() || self.0.contains(&part) {
            return self;
        }
        let [first, second, third] = self.0;
        if third != 0 {
            return Self::ANY;
        }
        // The zeros go behind the others.
        let mut all = [first, second, part];
        all.sort_unstable_by_key(|part| part.wrapping_sub(1));
        Self(all)
    }
}

/// What is known of a value that has parts.
#[derive(Debug)]
enum Shape {
    /// It came from `json.parse`: so did each part of it.
    Json,
    /// A list whose elements have these kinds and these parts.
    List(KindSet, Parts),
    /// What a declared record gives.
    Record(Rc<Declaration>),
}

/// The types that the files of one load write, each once.
#[derive(Debug, Default)]
pub(crate) struct Shapes(RefCell<Table>);

/// What a field is that each of several records has, or that some of them have not got it.
type Known = Option<(KindSet, Parts)>;

#[derive(Debug)]
struct Table {
    all: Vec<Shape>,
    lists: HashMap<(KindSet, [Part; 3]), Part>,
    /// The declared records, by the place where each is held: the table holds them too.
    records: HashMap<*const Declaration, Part>,
    /// What the fields are of one of several records, by their names, once they were asked for:
    /// nothing for one that some of these have not. Of a thousand records each would be asked
    /// anew wherever a field is read.
    fields: HashMap<Part, HashMap<Box<str>, Known>>,
    /// What no text of JSON has of a declared record, once it was asked for.
    not_in_json: HashMap<Part, Option<Rc<Misfit>>>,
}

impl Default for Table {
    fn default() -> Self {
        Self {
            all: vec![Shape::Json],
            lists: HashMap::default(),
            records: HashMap::default(),
            fields: HashMap::default(),
            not_in_json: HashMap::default(),
        }
    }
}

impl Table {
    /// The number of a shape that the table has not. Where there are more than numbers, nothing
    /// is known of a value of the others.
    fn push(&mut self, shape: Shape) -> Part {
        if self.all.len() == usize::from(Part::MAX) - 1 {
            return Part::MAX;
        }
        self.all.push(shape);
        self.all.len() as Part
    }

    /// The shape of a number, or nothing for one of which nothing is known.
    fn get(&self, part: Part) -> Option<&Shape> {
        self.all.get(usize::from(part).checked_sub(1)?)
    }

    fn record(&mut self, of: &Rc<Declaration>) -> Part {
        if let Some(part) = self.records.get(&Rc::as_ptr(of)) {
            return *part;
        }
        let part = self.push(Shape::Record(of.clone()));
        self.records.insert(Rc::as_ptr(of), part);
        part
    }

    /// The parts of a value as an element of a list has them.
    fn parts<'h>(&mut self, said: Said<'h>) -> Parts {
        match said.within {
            Within::Nothing => Parts::NONE,
            Within::Parts(parts) => parts,
            Within::Elements(kinds, parts) => {
                let known = self.lists.get(&(kinds, parts.0)).copied();
                Parts::one(known.unwrap_or_else(|| {
                    let part = self.push(Shape::List(kinds, parts));
                    self.lists.insert((kinds, parts.0), part);
                    part
                }))
            }
            Within::Of(_) | Within::Any => Parts::ANY,
        }
    }

    /// What a value is that a type has read.
    fn read<'h>(&mut self, reads: &Reads) -> Said<'h> {
        match reads {
            Reads::Of(kinds) => Said::of(kinds_of(*kinds)),
            Reads::OneOf(_) => Said::of(TEXT),
            Reads::List(of) => {
                let element = self.read(of);
                let parts = self.parts(element);
                Said {
                    kinds: LIST,
                    within: Within::Elements(element.kinds, parts),
                }
            }
            Reads::Record(of) => self.of_record(of),
        }
    }

    /// What a field is of a value that a declared record has read, or nothing where that has
    /// not such a field. One of several records has those that each of these has.
    fn field<'h>(&mut self, part: Part, of: &Declaration, name: &str) -> Option<Said<'h>> {
        let several = match &of.of {
            Of::Fields(fields) => return fields.named(name).map(|field| self.of_field(field)),
            Of::Several(several) => several,
            // A list has no fields, and no shape of this kind.
            Of::List(..) => return None,
        };
        let asked = self.fields.get(&part).and_then(|known| known.get(name));
        if let Some(known) = asked {
            let (kinds, parts) = (*known)?;
            return Some(with_parts(kinds, parts, self));
        }
        let mut all = Some(Said::NOTHING);
        for one in &several.all {
            let field = one.fields().and_then(|fields| fields.named(name));
            let field = field.map(|field| self.of_field(field));
            all = all.zip(field).map(|(all, field)| all.or(field));
            if all.is_none() {
                break;
            }
        }
        let known = all.map(|said| (said.kinds, self.parts(said)));
        self.fields
            .entry(part)
            .or_default()
            .insert(name.into(), known);
        all
    }

    /// What a field gives that a declared record has read.
    fn of_field<'h>(&mut self, field: &Field) -> Said<'h> {
        let mut said = self.read(&field.reads);
        match &field.default {
            Some(Value::None) => said.kinds = said.kinds.with(NONE),
            // What is `none` is taken for one that is not there.
            Some(_) => said.kinds = said.kinds.without(NONE),
            None => {}
        }
        said
    }

    /// What a value is that a declared record has read, or a declared list.
    fn of_record<'h>(&mut self, of: &Rc<Declaration>) -> Said<'h> {
        if let Of::List(reads, _) = &of.of {
            return self.read(reads);
        }
        let within = match self.record(of) {
            Part::MAX => Within::Any,
            part => Within::Parts(Parts::one(part)),
        };
        Said {
            kinds: RECORD,
            within,
        }
    }
}

/// A value of these kinds with these parts.
fn with_parts<'h>(kinds: KindSet, parts: Parts, table: &Table) -> Said<'h> {
    let within = match parts.0 {
        [0, ..] => Within::Nothing,
        [Part::MAX, ..] => Within::Any,
        [one, 0, _] => match table.get(one) {
            Some(Shape::List(kinds, parts)) => Within::Elements(*kinds, *parts),
            _ => Within::Parts(parts),
        },
        _ => Within::Parts(parts),
    };
    Said { kinds, within }
}

impl Shapes {
    /// What a value is that a type has read.
    pub(super) fn read<'h>(&self, reads: &Reads) -> Said<'h> {
        self.0.borrow_mut().read(reads)
    }

    /// What a value is that a declared record has read.
    pub(super) fn record<'h>(&self, of: &Rc<Declaration>) -> Said<'h> {
        self.0.borrow_mut().of_record(of)
    }

    /// What `json.parse` gives.
    pub(super) const fn of_json<'h>(&self) -> Said<'h> {
        Said {
            kinds: JSON,
            within: Within::Parts(Parts::JSON),
        }
    }

    /// An element of a value whose elements have these kinds and parts.
    pub(super) fn with_parts<'h>(&self, kinds: KindSet, parts: Parts) -> Said<'h> {
        with_parts(kinds, parts, &self.0.borrow())
    }

    /// An element of what these are, where it is a list.
    pub(super) fn element<'h>(&self, parts: Parts) -> Said<'h> {
        let table = self.0.borrow();
        parts.all().fold(Said::NOTHING, |all, part| {
            all.or(match table.get(part) {
                None => Said::ANY,
                Some(Shape::Json) => with_parts(JSON, Parts::JSON, &table),
                Some(Shape::List(kinds, parts)) => with_parts(*kinds, *parts, &table),
                Some(Shape::Record(_)) => Said::NOTHING,
            })
        })
    }

    /// A field of what these are, where it is a record. Of one that a declared record has not
    /// it is told, and nothing gives it a value.
    pub(super) fn field<'h>(&self, parts: Parts, name: Option<&str>) -> Said<'h> {
        let mut table = self.0.borrow_mut();
        parts.all().fold(Said::NOTHING, |all, part| {
            let of = match table.get(part) {
                None => return all.or(Said::ANY),
                Some(Shape::Json) => return all.or(with_parts(JSON, Parts::JSON, &table)),
                Some(Shape::List(..)) => return all,
                Some(Shape::Record(of)) => of.clone(),
            };
            let Some(name) = name else {
                return all.or(Said::ANY);
            };
            match table.field(part, &of, name) {
                Some(said) => all.or(said),
                None => all,
            }
        })
    }

    /// The declared records among these, where each that is a record is one, and how many of
    /// them have a field.
    fn declared(&self, parts: Parts, name: &str) -> Option<(Vec<Rc<Declaration>>, usize)> {
        let mut table = self.0.borrow_mut();
        let (mut all, mut have) = (Vec::new(), 0);
        for part in parts.all() {
            let of = match table.get(part) {
                None | Some(Shape::Json) => return None,
                Some(Shape::List(..)) => continue,
                Some(Shape::Record(of)) => of.clone(),
            };
            have += usize::from(table.field(part, &of, name).is_some());
            all.push(of);
        }
        (!all.is_empty()).then_some((all, have))
    }

    /// The declared records that a value may be, where each that is a record is one.
    pub(super) fn records(&self, parts: Parts) -> Option<Vec<Rc<Declaration>>> {
        let table = self.0.borrow();
        let mut all = Vec::new();
        for part in parts.all() {
            match table.get(part)? {
                Shape::Json => return None,
                Shape::List(..) => {}
                Shape::Record(of) => all.push(of.clone()),
            }
        }
        (!all.is_empty()).then_some(all)
    }

    /// The parts of a value that a declared record has read.
    pub(super) fn parts_of(&self, of: &Rc<Declaration>) -> Parts {
        Parts::one(self.0.borrow_mut().record(of))
    }

    /// What of a declared record no text of JSON has: the first field that it needs and that
    /// is of a kind which JSON lacks.
    fn not_in_json(&self, of: &Rc<Declaration>) -> Option<Rc<Misfit>> {
        let mut table = self.0.borrow_mut();
        let part = table.record(of);
        if part == Part::MAX {
            return None;
        }
        if let Some(known) = table.not_in_json.get(&part) {
            return known.clone();
        }
        let mut way = Vec::new();
        let found = lacks_in_json(of, &mut way);
        let found = found.map(|takes| Rc::new(Misfit::of_kind(way, takes, JSON.without(NONE))));
        table.not_in_json.insert(part, found.clone());
        found
    }
}

/// The first field that a declared record needs and that JSON never has, with the way to it.
/// One in a list may be missing, since the list may be empty. One of several records may be
/// read from JSON where one of these may be.
fn lacks_in_json(of: &Declaration, way: &mut Vec<Way>) -> Option<Kinds> {
    let fields = match &of.of {
        Of::Fields(fields) => &fields.all,
        // It may be empty.
        Of::List(..) => return None,
        Of::Several(several) => {
            let mut first = None;
            for one in &several.all {
                let mut inside = Vec::new();
                let lacks = lacks_in_json(one, &mut inside)?;
                first.get_or_insert((inside, lacks));
            }
            let (inside, lacks) = first?;
            way.extend(inside);
            return Some(lacks);
        }
    };
    let needed = fields.iter().filter(|field| field.default.is_none());
    for field in needed {
        way.push(Way::Field(field.name.clone()));
        let found = match &field.reads {
            Reads::Of(kinds) => (!kinds_of(*kinds).meets(JSON)).then_some(*kinds),
            Reads::Record(of) => lacks_in_json(of, way),
            Reads::OneOf(_) | Reads::List(_) => None,
        };
        if found.is_some() {
            return found;
        }
        way.pop();
    }
    None
}

/// The names in backticks, with `and` before the last. Of many the first of them.
pub(super) fn listed(names: &[&str]) -> String {
    listed_of(names.len(), names.iter())
}

/// So many names, of which no more are made than are shown.
pub(super) fn listed_of(count: usize, names: impl Iterator<Item = impl AsRef<str>>) -> String {
    let mut all = String::new();
    for (at, name) in names.take(MOST_NAMES).enumerate() {
        all.push_str(match at {
            0 => "",
            at if at + 1 == count => " and ",
            _ => ", ",
        });
        all.push('`');
        all.push_str(name.as_ref());
        all.push('`');
    }
    if count > MOST_NAMES {
        all.push_str(&format!(" and {} more", count - MOST_NAMES));
    }
    all
}

/// How many names a message or a hint has.
const MOST_NAMES: usize = 12;

impl<'h> Look<'_, 'h, '_> {
    /// `r.name` of a record that a file declares: a field that it does not declare.
    pub(super) fn declared_field(&mut self, base: At, key: At) {
        let Said { kinds, within } = self.of[base as usize];
        // A time has fields of its own.
        let (Within::Parts(parts), Some(name)) = (within, written_text(self.form, key)) else {
            return;
        };
        if !kinds.has(Kind::Record) || kinds.has(Kind::Time) {
            return;
        }
        let Some((all, 0)) = self.ahead.shapes.declared(parts, name) else {
            return;
        };
        let records: Vec<&str> = all.iter().map(|of| of.name.as_str()).collect();
        let span = self.span(key);
        // One of several records may be one that has it.
        let each = || all.iter().flat_map(|of| of.each());
        let has = |of: &&Rc<Declaration>| {
            let fields = of.fields();
            fields.is_some_and(|fields| fields.named(name).is_some())
        };
        if let Some(with) = each().find(has) {
            let without = each().filter(|of| !has(of));
            let without: Vec<String> = without.map(|of| self.called(of)).collect();
            let without: Vec<&str> = without.iter().map(String::as_str).collect();
            let message = format!(
                "{} may be a record without a field `{name}`: {}",
                listed(&records),
                listed(&without)
            );
            let of = self.span(base).of(self.source);
            let of = if of.len() < 60 { of } else { "VALUE" };
            let with = self.called(with);
            let hint = if !self.ahead.are_of_one(&all) {
                format!("`{with}({of}).{name}` reads it as one that has it")
            } else if of.split('.').all(token::is_word) {
                format!("a part `{with}` of `match {of}` can read it")
            } else {
                format!("a part `{with}` of `match x` can read it, with `let x = {of}` before that")
            };
            let about = About::named_in(name, records[0]);
            let found = Found::error(Code::NoField, span, message).about(about);
            return self.tell_once(found.hint(hint));
        }
        let message = match records.as_slice() {
            [one] => format!("`{one}` declares no field `{name}`"),
            _ => format!("none of {} declares a field `{name}`", listed(&records)),
        };
        let known = || {
            let fields = each().filter_map(|of| of.fields());
            fields
                .flat_map(|fields| &fields.all)
                .map(|field| &field.name)
        };
        let near = nearest_within(name, known().map(Text::as_str), &mut self.near);
        let mut found = Found::error(Code::NoField, span, message).about(match &records[..] {
            [one] => About::named_in(name, one),
            _ => About::named(name),
        });
        if let [near] = near.as_slice() {
            // `r["name"]` is a text, and `r.name` a word.
            if span.of(self.source).starts_with(['"', '\'']) {
                let mut text = String::new();
                crate::json::write_text(&mut text, near);
                found = found.fix(text);
            } else if token::is_word(near) {
                found = found.fix(near.as_str());
            }
        }
        if near.is_empty() {
            let mut met = HashSet::default();
            let mut names: Vec<&str> = known()
                .map(Text::as_str)
                .filter(|name| met.insert(*name))
                .take(MOST_NAMES + 1)
                .collect();
            let more = if names.len() > MOST_NAMES {
                ", …"
            } else {
                ""
            };
            names.truncate(MOST_NAMES);
            if !names.is_empty() {
                let names: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
                found = found.hint(format!("its fields are {}{more}", names.join(", ")));
            }
        }
        self.tell_once(found.nearest(near));
    }

    /// `r.name ?? x` where the field always has a value.
    pub(super) fn never_none(&mut self, first: At, second: At) {
        let Node::Index { base, key } = &self.form.nodes[first as usize] else {
            return;
        };
        let Some(name) = written_text(self.form, *key) else {
            return;
        };
        // What stands before it was given a name, so that no failure of it comes here.
        if !self.is_certain(first) {
            return;
        }
        let Within::Parts(parts) = self.of[*base as usize].within else {
            return;
        };
        let Some((all, _)) = self.ahead.shapes.declared(parts, name) else {
            return;
        };
        let (before, after) = (self.span(first), self.span(second));
        let Some(mark) = token::mark_between(self.source, before, after, "??") else {
            return;
        };
        let records: Vec<&str> = all.iter().map(|of| of.name.as_str()).collect();
        let shown = format!("the field `{name}` of {}", listed(&records));
        let message = crate::names::never_taken(&shown);
        let hint = "a field that may be `none` has `= none` behind its type, in the declaration of its record";
        self.tell_once(Found::warning(Code::NeverNone, mark, message).hint(hint));
    }

    /// Whether computing a value never fails and never gives `none`: a name of the run, and
    /// the fields of a declared record in it.
    fn is_certain(&self, at: At) -> bool {
        let mut open = at;
        loop {
            let kinds = self.kinds(open);
            let is_inside = open != at;
            if kinds.has(Kind::None) || kinds == KindSet::EMPTY || is_inside && kinds != RECORD {
                return false;
            }
            match &self.form.nodes[open as usize] {
                Node::Slot(_) => return true,
                Node::Index { base, key } => {
                    let (Some(name), Within::Parts(parts)) = (
                        written_text(self.form, *key),
                        self.of[*base as usize].within,
                    ) else {
                        return false;
                    };
                    let all = self.ahead.shapes.declared(parts, name);
                    if all.is_none_or(|(all, have)| have < all.len()) {
                        return false;
                    }
                    open = *base;
                }
                _ => return false,
            }
        }
    }

    /// `NAME(x)` of a declared record, or of a declared list.
    pub(super) fn read(&mut self, of: &Rc<Declaration>, value: At) {
        let (name, reads) = (of.name.as_str(), of.reads());
        if self.said(value) == TEXT {
            let kinds = Misfit::of_kind(Vec::new(), reads.kinds(), TEXT);
            let (message, about) = kinds.said(&Spot::Named(name), &FailureCode::BadArguments);
            let span = self.span(value);
            let source = self.source;
            let hint = if span.of(source).len() < 60 {
                format!(
                    "`{name}(json.parse({}))` reads it from JSON",
                    span.of(source)
                )
            } else {
                format!("`{name}(json.parse(t))` reads a text of JSON")
            };
            let found = Found::error(Code::BadArguments, span, message);
            return self.tell_of(found, Some(hint), about);
        }
        self.reads(value, &reads, false, &Spot::Named(name), &mut Vec::new());
    }

    /// A value that a type of the file reads: one that is written is held to it part by part,
    /// and of another its kinds. `way` leads to it from what `at` names. `or_none` says that
    /// `none` is taken there beside the type.
    pub(super) fn reads(
        &mut self,
        value: At,
        reads: &Reads,
        or_none: bool,
        at: &Spot<'_>,
        way: &mut Vec<Way>,
    ) {
        // What may be `none`, and fits then, is told of nowhere.
        if or_none && self.kinds(value).has(Kind::None) {
            return;
        }
        let form = self.form;
        match (&form.nodes[value as usize], reads) {
            (Node::Record(fields), Reads::Record(of)) => {
                if let Some(of) = self.read_as(value, fields, of, at, way) {
                    self.written_record(value, fields, of, at, way);
                }
                return;
            }
            (Node::List(elements), Reads::List(of)) => {
                for (place, element) in elements.iter().enumerate() {
                    way.push(Way::At(place));
                    self.reads(*element, of, false, at, way);
                    way.pop();
                }
                return;
            }
            (Node::Constant(Value::Text(text)), Reads::OneOf(texts)) => {
                if !texts.has_text(text.as_str()) {
                    let misfit = Misfit::of_one(way.clone(), texts);
                    self.misfit(self.span(value), &misfit, at, None);
                }
                return;
            }
            _ => {}
        }
        let takes = reads.kinds();
        let is_none = matches!(form.nodes[value as usize], Node::Constant(Value::None));
        if !self.may(value, kinds_of(takes)) || is_none && !kinds_of(takes).has(Kind::None) {
            let given = if is_none { NONE } else { self.said(value) };
            let misfit = Misfit::of_kind(way.clone(), takes, given);
            return self.misfit(self.span(value), &misfit, at, None);
        }
        let of_json = self.of[value as usize].within == Within::Parts(Parts::JSON);
        if let (Reads::Record(of), true) = (reads, of_json)
            && let Some(misfit) = self.ahead.shapes.not_in_json(of)
        {
            let hint = misfit.takes().and_then(json_has_none);
            let misfit = misfit.after(way);
            self.misfit(self.span(value), &misfit, at, hint);
        }
    }

    fn misfit(&mut self, span: Span, misfit: &Misfit, at: &Spot<'_>, hint: Option<&str>) {
        let (message, about) = misfit.said(at, &FailureCode::BadArguments);
        let found = Found::error(Code::BadArguments, span, message);
        self.tell_of(found, hint.map(str::to_owned), about);
    }

    /// The declared record, with its fields, as which one that is written is read. Of one of
    /// several the tag says it: where that fits none of them it is told, and where it is not
    /// known, nothing is.
    fn read_as<'d>(
        &mut self,
        record: At,
        fields: &[(FieldKey, At)],
        of: &'d Rc<Declaration>,
        at: &Spot<'_>,
        way: &mut Vec<Way>,
    ) -> Option<&'d Rc<Declaration>> {
        let Of::Several(several) = &of.of else {
            return Some(of);
        };
        let mut last = None;
        for (key, value) in fields.iter().rev() {
            match key {
                FieldKey::Name(name) if *name == several.tag => {
                    last = Some(*value);
                    break;
                }
                FieldKey::Name(_) => {}
                // It may be the tag.
                _ => return None,
            }
        }
        let Some(tag) = last else {
            let misfit = Misfit::lacks(way.clone(), several.tag.clone());
            self.misfit(self.span(record), &misfit, at, None);
            return None;
        };
        let inside = |way: &mut Vec<Way>| {
            let mut way = way.clone();
            way.push(Way::Field(several.tag.clone()));
            way
        };
        let misfit = match &self.form.nodes[tag as usize] {
            Node::Constant(Value::Text(text)) => match several.by_tag(text) {
                Some(of) => return Some(of),
                None => Misfit::of_tag(inside(way), text, &several.tags),
            },
            _ if self.may(tag, TEXT) => return None,
            _ => Misfit::of_kind(inside(way), Kinds::TEXT, self.said(tag)),
        };
        self.misfit(self.span(tag), &misfit, at, None);
        None
    }

    /// A record that is written where one that is declared with fields reads it.
    fn written_record(
        &mut self,
        record: At,
        fields: &[(FieldKey, At)],
        of: &Declaration,
        at: &Spot<'_>,
        way: &mut Vec<Way>,
    ) {
        let Some(declared) = of.fields() else { return };
        // Of two fields with one name the record has the last, and one whose name is computed
        // may be any of them.
        let is_computed = |(key, _): &(FieldKey, At)| !matches!(key, FieldKey::Name(_));
        let computed = fields.iter().rposition(is_computed);
        let mut last: HashMap<&str, usize> = HashMap::default();
        for (place, (key, _)) in fields.iter().enumerate() {
            if let FieldKey::Name(name) = key {
                last.insert(name.as_str(), place);
            }
        }
        // Where the names stand is looked for once, however many of them are not declared.
        let mut keys: Option<Vec<Span>> = None;
        for (place, (key, value)) in fields.iter().enumerate() {
            let FieldKey::Name(name) = key else {
                continue;
            };
            let Some(field) = declared.named(name.as_str()) else {
                let whole = self.span(record);
                let keys = keys.get_or_insert_with(|| self.keys_of(whole));
                let span = keys.get(place).copied().unwrap_or(whole);
                let found = no_field(name.as_str(), span, of, &mut self.near);
                self.tell_once(found);
                continue;
            };
            let is_replaced = last.get(name.as_str()) != Some(&place)
                || computed.is_some_and(|computed| computed > place);
            if is_replaced {
                continue;
            }
            // One that is `none` is as one that is left out.
            let or_none = field.default.is_some();
            way.push(Way::Field(name.clone()));
            self.reads(*value, &field.reads, or_none, at, way);
            way.pop();
        }
        if computed.is_some() {
            return;
        }
        let lacks = |field: &&crate::reads::Field| {
            field.default.is_none() && !last.contains_key(field.name.as_str())
        };
        if let Some(field) = declared.all.iter().find(lacks) {
            let misfit = Misfit::lacks(way.clone(), field.name.clone());
            self.misfit(self.span(record), &misfit, at, None);
        }
    }

    /// Where the names of the fields stand in a record that is written.
    fn keys_of(&self, record: Span) -> Vec<Span> {
        let mut all = Vec::new();
        let mut deep = 0_usize;
        // A name stands behind the bracket and behind each comma.
        let mut is_next = false;
        for token in token::lex(record.of(self.source)).tokens {
            if is_next {
                let start = record.start as usize;
                all.push(Span::new(
                    start + token.span.start as usize,
                    start + token.span.end as usize,
                ));
            }
            is_next = false;
            match token.opens() {
                Some(true) => {
                    deep += 1;
                    is_next = deep == 1;
                }
                Some(false) => deep = deep.saturating_sub(1),
                None => is_next = deep == 1 && token.kind == token::Kind::Mark(token::Mark::Comma),
            }
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::super::INT;
    use super::*;
    use crate::one_of::OneOf;

    #[test]
    fn the_parts_of_several_values_are_in_one_order() {
        let of = |all: &[Part]| {
            all.iter()
                .fold(Parts::NONE, |parts, part| parts.or(Parts::one(*part)))
        };
        assert_eq!(of(&[7, 3]), of(&[3, 7, 3]));
        assert_eq!(of(&[9, 3, 7]).0, [3, 7, 9]);
        assert_eq!(of(&[9, 3]).0, [3, 9, 0]);
        assert!(of(&[1, 2, 3, 4]).is_any());
        assert!(Parts::ANY.or(of(&[1])).is_any() && of(&[1]).or(Parts::ANY).is_any());
        assert_eq!(Parts::NONE.or(of(&[2])), of(&[2]));
        assert!(!of(&[1, 2, 3]).is_any() && !Parts::NONE.is_any());
    }

    /// The first of them stay what they are, and a list of lists beyond them is one of which
    /// nothing is known.
    #[test]
    fn of_more_shapes_than_numbers_nothing_is_known() {
        let mut table = Table::default();
        let list = |of: Reads| Reads::List(Rc::new(of));
        let nested = list(list(Reads::OneOf(Rc::new(OneOf::new(Vec::new())))));
        let first = table.read(&nested);
        while table.push(Shape::Json) != Part::MAX {}
        assert_eq!(table.all.len(), usize::from(Part::MAX) - 1);
        assert!(table.read(&nested) == first);
        let others = table.read(&list(list(Reads::Of(Kinds::INTEGER))));
        assert_eq!(others.kinds, LIST);
        let (known, unknown) = (Shapes(RefCell::new(table)), |said: Said<'_>| {
            matches!(said.within, Within::Any)
        });
        assert!(!unknown(first.element(&known)));
        assert!(unknown(others.element(&known)));
        // So is a declared record, by itself and as an element.
        let field = Field {
            name: Text::new("a"),
            reads: Reads::Of(Kinds::INTEGER),
            default: None,
            description: Vec::new(),
        };
        let of = Declaration::new(Text::new("r"), Vec::new(), vec![field]);
        let of = Rc::new(of);
        assert!(unknown(known.record(&of)) && unknown(known.read(&Reads::Record(of.clone()))));
        let all = known.read(&list(Reads::Record(of.clone())));
        assert!(unknown(all.element(&known)));
        assert!(known.not_in_json(&of).is_none());
        let parts = Parts::one(Part::MAX);
        assert!(unknown(known.element(parts)) && unknown(known.field(parts, Some("a"))));
        assert!(known.declared(parts, "a").is_none());
    }

    #[test]
    fn json_has_no_times_and_no_bytes() {
        assert!(JSON.has(Kind::Record) && JSON.has(Kind::None) && JSON.meets(INT));
        let lacks = [Kind::Time, Kind::Duration, Kind::Bytes];
        assert!(lacks.into_iter().all(|kind| !JSON.has(kind)));
    }
}

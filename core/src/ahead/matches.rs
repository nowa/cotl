//! What is known of the value of a `match` (RFC 0017, "The language: one of several
//! records"): which records it may be, what is left of these in each part, and whether every
//! value that there may be has its part.
//!
//! What a value may be is looked for once for each `match` and each knowledge of its value: a
//! file may name a thousand records, and ask for one of them in each of a thousand parts.

use std::rc::Rc;

use super::declared::{Parts, listed_of};
use super::never_equal::{Never, Once, Stands};
use super::{Ahead, BOOL, INT, Look, NONE, NUMBER, RECORD, Said, Within, written_text};
use crate::about::About;
use crate::finding::{Code, Found};
use crate::flow::Write;
use crate::form::{At, CaseOf, Matched, MatchedPart, Node, Told};
use crate::functions::KindSet;
use crate::json::Json;
use crate::one_of::OneOf;
use crate::reads::{Declaration, Of, Reads, Several};
use crate::span::Span;
use crate::tables::{HashMap, HashSet};
use crate::value::{Kind, Text, Value};

/// How many names are followed to where a text comes from.
const FOLLOWED: usize = 64;
/// How many of the declarations that name a record are asked whether they name others too.
const ASKED: usize = 64;

/// How many records and written texts the `match`es of a file go through together: for each
/// `match` those of the declaration by which its value was read, or the texts of its type
/// where one has no part, and the texts by which each part is told from the others. A line
/// may name a thousand records, and a file have ten thousand of such lines. A text counts by
/// [`weight`].
const MOST_ASKED: u64 = 1_000_000;

/// The most bytes that a message has of a name or of a value.
const LONGEST: usize = 100;

/// What was found of the values of the `match`es of a file, and of the declarations that name
/// several records.
#[derive(Default)]
pub(super) struct Matches {
    /// For each record the declarations that name it, in the order of the form.
    naming: Option<HashMap<*const Declaration, Vec<Rc<Declaration>>>>,
    /// The places of the records in a declaration that names them.
    places: HashMap<*const Declaration, Rc<Places>>,
    /// What each part has, by the number of the `match` and the parts of its value.
    shared: HashMap<(u32, Parts), Option<Rc<Shared>>>,
    joined: HashMap<(Parts, Parts), Option<Parts>>,
    /// The texts that a value is one of, by the type that names them.
    texts: HashMap<TextsOf, Option<Rc<OneOf>>>,
    /// See [`MOST_ASKED`].
    asked: u64,
}

type Places = HashMap<*const Declaration, usize>;

/// What each part of a `match` has of the records that its value may be.
pub(super) struct Shared {
    of: Rc<Declaration>,
    /// The parts of the value, as each part of the `match` knows them, or nothing where no
    /// record is left for it.
    parts: Vec<Option<Parts>>,
    /// The records that a part names and that the declaration does not: the number of the
    /// part, and that of the name in it.
    foreign: Vec<(usize, usize)>,
    /// The names of records that are never met: those that the value is not, and those that a
    /// part has already, which is the last number.
    never: Vec<(usize, usize, Option<usize>)>,
    /// The records that the value may be.
    may: Vec<Rc<Declaration>>,
    /// Those of them that no part has.
    left: Vec<Rc<Declaration>>,
}

/// Which type names the texts of a value.
#[derive(PartialEq, Eq, Hash)]
enum TextsOf {
    /// That of a parameter, by its place.
    Param(*const OneOf),
    /// That of a field of what these are.
    Field(Parts, Box<str>),
}

/// The values that there may be, where the file itself says it.
enum Closed {
    /// Anything of its kinds.
    Not,
    /// One of the records that the value may be, and whether each has a part before an `else`.
    Records {
        all_have: bool,
    },
    /// One of the texts that a type of the file names.
    Texts(Rc<OneOf>),
    Bool,
}

/// A written value as `==` holds it: `1` and `1.0` are one.
#[derive(PartialEq, Eq, Hash)]
enum Key<'v> {
    None,
    Bool(bool),
    Int(i64),
    Num(u64),
    Duration(i64),
    Text(&'v str),
    Bytes(&'v [u8]),
}

fn key(value: &Value) -> Option<Key<'_>> {
    Some(match value {
        Value::None => Key::None,
        Value::Bool(_) => Key::Bool(value.holds()),
        Value::Int(int) => Key::Int(*int),
        Value::Num(num) => match whole(num.get()) {
            Some(int) => Key::Int(int),
            None => Key::Num(num.get().to_bits()),
        },
        Value::Duration(duration) => Key::Duration(duration.0),
        Value::Text(text) => Key::Text(text.as_str()),
        Value::Bytes(bytes) => Key::Bytes(bytes.as_slice()),
        Value::Time(_) | Value::List(_) | Value::Record(_) => return None,
    })
}

/// The int that a number is, where it is one. Past these bounds no int is the same.
fn whole(num: f64) -> Option<i64> {
    let bound = 2.0_f64.powi(63);
    (num.fract() == 0.0 && num >= -bound && num < bound).then_some(num as i64)
}

/// The record that takes every text that the others do not.
fn rest_of(of: &Declaration) -> Option<usize> {
    match &of.of {
        Of::Several(several) => several.rest,
        Of::Fields(_) => None,
    }
}

/// The records of a declaration that a value may be read as: none behind the one that takes
/// every text.
fn read_of(of: &Rc<Declaration>) -> &[Rc<Declaration>] {
    let all = of.each();
    &all[..rest_of(of).map_or(all.len(), |rest| rest + 1)]
}

/// The declaration of which one is a part, or itself.
fn whole_of(of: &Rc<Declaration>) -> &Rc<Declaration> {
    match &of.of {
        Of::Several(several) => several.part_of.as_ref().unwrap_or(of),
        Of::Fields(_) => of,
    }
}

impl Matches {
    /// Whether no more is looked at: so much was gone through.
    fn is_over(&self) -> bool {
        self.asked > MOST_ASKED
    }

    /// The places of the records of a declaration.
    fn places(&mut self, of: &Rc<Declaration>) -> Rc<Places> {
        let places = self.places.entry(Rc::as_ptr(of)).or_insert_with(|| {
            let all = read_of(of).iter().enumerate();
            Rc::new(all.map(|(at, one)| (Rc::as_ptr(one), at)).collect())
        });
        places.clone()
    }

    /// Whether a value that was read as this record alone is one that the declaration reads as
    /// it too. That is not so of the record that takes every text: such a value may have the
    /// text of another.
    fn holds(&mut self, of: &Rc<Declaration>, one: &Rc<Declaration>) -> bool {
        let at = self.places(of).get(&Rc::as_ptr(one)).copied();
        at.is_some_and(|at| rest_of(of) != Some(at))
    }

    /// Whether one of these is among those of the other.
    fn has(&mut self, of: &Rc<Declaration>, one: &Rc<Declaration>) -> bool {
        if of.fields().is_some() {
            return false;
        }
        if one.fields().is_some() {
            return self.holds(of, one);
        }
        let places = self.places(of);
        let mut all = read_of(one).iter();
        Rc::ptr_eq(whole_of(of), whole_of(one))
            && all.all(|one| places.contains_key(&Rc::as_ptr(one)))
    }

    /// The declaration by which a value was read that is one of these, or could have been.
    /// `records` are those of the form.
    fn whole(
        &mut self,
        records: &[Rc<Declaration>],
        all: &[Rc<Declaration>],
    ) -> Option<Rc<Declaration>> {
        let alone: Vec<_> = all.iter().filter(|of| of.fields().is_some()).collect();
        let mut several = all.iter().filter(|of| of.fields().is_none()).map(whole_of);
        if let Some(first) = several.next() {
            let fits = several.all(|other| Rc::ptr_eq(first, other))
                && alone.iter().all(|one| self.holds(first, one));
            return fits.then(|| first.clone());
        }
        let naming = self.naming(records, alone.first()?);
        let naming: Vec<_> = naming.iter().take(ASKED).cloned().collect();
        let mut naming = naming.into_iter();
        naming.find(|of| alone.iter().all(|one| self.holds(of, one)))
    }

    /// The declarations of a form that name a record.
    fn naming(&mut self, records: &[Rc<Declaration>], one: &Rc<Declaration>) -> &[Rc<Declaration>] {
        let naming = self.naming.get_or_insert_with(|| {
            let mut naming: HashMap<_, Vec<_>> = HashMap::default();
            for of in records.iter().filter(|of| of.fields().is_none()) {
                for one in read_of(of) {
                    let all: &mut Vec<_> = naming.entry(Rc::as_ptr(one)).or_default();
                    all.push(of.clone());
                }
            }
            naming
        });
        naming.get(&Rc::as_ptr(one)).map_or(&[], Vec::as_slice)
    }
}

impl<'h> Ahead<'h, '_> {
    /// What each part of a `match` has of the records that these are, where all of them were
    /// read by one declaration.
    fn shared(&self, number: u32, matched: &Matched, parts: Parts) -> Option<Rc<Shared>> {
        let mut known = self.matches.borrow_mut();
        if let Some(shared) = known.shared.get(&(number, parts)) {
            return shared.clone();
        }
        let shared = self.share(&mut known, matched, parts).map(Rc::new);
        known.shared.insert((number, parts), shared.clone());
        shared
    }

    fn share(&self, known: &mut Matches, matched: &Matched, parts: Parts) -> Option<Shared> {
        let all = self.shapes.records(parts)?;
        let of = known.whole(self.records, &all)?;
        let records = read_of(&of);
        known.asked += of.each().len() as u64;
        if known.is_over() {
            return None;
        }
        let places = known.places(&of);
        let behind = &of.each()[records.len()..];
        let behind: HashSet<_> = behind.iter().map(Rc::as_ptr).collect();
        let mut may = vec![false; records.len()];
        for one in all.iter().flat_map(read_of) {
            if let Some(at) = places.get(&Rc::as_ptr(one)) {
                may[*at] = true;
            }
        }
        // The part that has each of the records.
        let mut by = vec![None; records.len()];
        let (mut foreign, mut never) = (Vec::new(), Vec::new());
        for (number, part) in matched.parts.iter().enumerate() {
            for (case, (_, one)) in part.cases.iter().enumerate() {
                let CaseOf::Record(one) = one else { continue };
                match places.get(&Rc::as_ptr(one)) {
                    Some(at) if may[*at] && by[*at].is_none() => by[*at] = Some(number),
                    Some(at) => never.push((number, case, by[*at])),
                    // One behind the record that takes every text is never read.
                    None if behind.contains(&Rc::as_ptr(one)) => never.push((number, case, None)),
                    None => foreign.push((number, case)),
                }
            }
            if part.is_else {
                let left = by.iter_mut().zip(&may);
                for (by, _) in left.filter(|(by, may)| by.is_none() && **may) {
                    *by = Some(number);
                }
            }
        }
        let mut of_part = vec![Vec::new(); matched.parts.len()];
        let mut left = Vec::new();
        for ((one, by), may) in records.iter().zip(by).zip(&may) {
            match by {
                Some(part) => of_part[part].push(one.clone()),
                None if *may => left.push(one.clone()),
                None => {}
            }
        }
        let of_part = of_part.into_iter().map(|all| {
            let some = Declaration::some_of(&of, all)?;
            Some(self.shapes.parts_of(&some))
        });
        let parts = of_part.collect();
        let may = records.iter().zip(may).filter(|(_, may)| *may);
        Some(Shared {
            may: may.map(|(one, _)| one.clone()).collect(),
            parts,
            of,
            foreign,
            never,
            left,
        })
    }

    /// What is known of a value where a part of the `match` on it reads it.
    #[cold]
    pub(super) fn in_part(&self, matched: &[Matched], of: (u32, u32), said: Said<'h>) -> Said<'h> {
        let (number, part) = of;
        let matched = &matched[number as usize];
        // One part alone has `none`, whatever else the value may be.
        let said = if matched.none == Some(part) {
            said
        } else {
            said.without_none()
        };
        let Within::Parts(parts) = said.within else {
            return said;
        };
        let Some(shared) = self.shared(number, matched, parts) else {
            return said;
        };
        let part = part as usize;
        let mut kinds = KindSet::EMPTY;
        if said.kinds.has(Kind::None) {
            kinds = NONE;
        }
        match shared.parts[part] {
            Some(parts) => self.shapes.with_parts(kinds.with(RECORD), parts),
            None => Said::of(kinds),
        }
    }

    /// Whether one declaration has read a value that is one of these, so that a `match` tells
    /// which of them it is.
    pub(super) fn are_of_one(&self, all: &[Rc<Declaration>]) -> bool {
        let mut known = self.matches.borrow_mut();
        known.whole(self.records, all).is_some()
    }

    /// What a value has parts of that is one of these or one of those, where that is more than
    /// both together say: a record beside a declaration that names it is one of its records,
    /// and of more records than are held apart it is known by which declaration they were read.
    #[cold]
    pub(super) fn joined(&self, one: Parts, other: Parts) -> Option<Parts> {
        let mut known = self.matches.borrow_mut();
        if let Some(joined) = known.joined.get(&(one, other)) {
            return *joined;
        }
        let joined = self.join(&mut known, one, other);
        known.joined.insert((one, other), joined);
        joined
    }

    fn join(&self, known: &mut Matches, one: Parts, other: Parts) -> Option<Parts> {
        let mut all = self.shapes.records(one)?;
        for one in self.shapes.records(other)? {
            if !all.iter().any(|met| Rc::ptr_eq(met, &one)) {
                all.push(one);
            }
        }
        for one in &all {
            known.asked += read_of(one).len() as u64;
        }
        if known.is_over() {
            return None;
        }
        // Two that have one another are the same, which was seen.
        let is_in_another = |known: &mut Matches, one: &Rc<Declaration>| {
            let mut others = all.iter().filter(|other| !Rc::ptr_eq(one, other));
            others.any(|other| known.has(other, one))
        };
        let mut left = all.clone();
        left.retain(|one| !is_in_another(known, one));
        if left.len() > Parts::MOST {
            left = vec![known.whole(self.records, &left)?];
        }
        let parts = left.iter().map(|one| self.shapes.parts_of(one));
        Some(parts.fold(Parts::NONE, Parts::or))
    }
}

/// The texts of the tag of a record, where its type names them.
fn texts_of(one: &Declaration, tag: &Text) -> Option<Rc<OneOf>> {
    match &one.fields()?.named(tag.as_str())?.reads {
        Reads::OneOf(texts) => Some(texts.clone()),
        _ => None,
    }
}

/// What a text counts that is gone through or copied: one for each 64 bytes, or part of them.
fn weight(text: &str) -> u64 {
    text.len().div_ceil(64).max(1) as u64
}

/// The beginning of a name or a value that is long, for a message.
fn short(text: &str) -> String {
    match text.floor_char_boundary(LONGEST) {
        all if all == text.len() => text.to_owned(),
        cut => format!("{}…", &text[..cut]),
    }
}

/// A written value as a file has it.
fn shown(value: &Value) -> String {
    let mut shown = String::new();
    crate::ops::write(value, &mut shown);
    shown
}

impl<'l> Look<'l, '_, '_> {
    /// Holds each `match` to what its value may be. It gives what tells the records of each
    /// apart.
    pub(super) fn matches(&mut self, all: &'l [Matched]) -> Vec<Told> {
        let mut told = Vec::new();
        for (number, matched) in all.iter().enumerate() {
            if self.found.full() {
                break;
            }
            told.extend(self.matched(number as u32, matched));
            if self.ahead.matches.borrow().is_over() {
                let message = format!(
                    "the `match`es of a file go through at most {MOST_ASKED} records and written texts together, and with this one it is more"
                );
                self.tell(Code::Limit, matched.head, message, None);
                break;
            }
        }
        told
    }

    fn matched(&mut self, number: u32, matched: &'l Matched) -> Option<Told> {
        let Some(at) = matched.of else {
            // Nothing reads the value, so no part names one.
            if !matched.parts.iter().any(|part| part.is_else) {
                self.needs_else(matched);
            }
            return None;
        };
        let said = self.of[at as usize];
        // Nothing gives it a value: it is never computed, or what computes it fails, which is
        // told there.
        if !self.flow.is_used(at) || said.kinds == KindSet::EMPTY {
            return None;
        }
        let shared = match said.within {
            Within::Parts(parts) if said.kinds.without(NONE) == RECORD => {
                self.ahead.shared(number, matched, parts)
            }
            _ => None,
        };
        if let Some(shared) = shared {
            self.of_records(matched, said, &shared);
            return self.told_apart(number, matched, said, &shared);
        }
        if !self.not_read(at, matched) {
            // What a pack says of a value is no more than its word, and is a type here.
            let is_bool = said.kinds.without(NONE) == BOOL && said.within == Within::Nothing;
            let closed = match self.texts(at) {
                Some(texts) => Closed::Texts(texts),
                None if is_bool => Closed::Bool,
                None => Closed::Not,
            };
            self.of_written(at, matched, said.kinds, &closed, &[]);
        }
        None
    }

    /// Holds a `match` on one of several records to these.
    fn of_records(&mut self, matched: &'l Matched, said: Said<'_>, shared: &Shared) {
        let named = |look: &Self, part: usize, case: usize| {
            let (span, case) = &matched.parts[part].cases[case];
            let name = match case {
                CaseOf::Record(one) => look.called(one),
                CaseOf::Written(value) => shown(value),
            };
            (*span, name)
        };
        for (part, case) in &shared.foreign {
            if self.found.full() {
                return;
            }
            let (span, name) = named(self, *part, *case);
            let of = self.called(&shared.of);
            let message = format!("`{name}` is no record of `{of}`, by which this value was read");
            let records = self.listed(read_of(&shared.of));
            let hint = format!("the records of `{of}` are {records}");
            self.tell(Code::BadKind, span, message, Some(hint));
        }
        for (part, case, by) in &shared.never {
            let (span, name) = named(self, *part, *case);
            let why = match by {
                Some(by) if by == part => "this part names it already".to_owned(),
                Some(_) => "a part before this one has it".to_owned(),
                None => match shared.may.as_slice() {
                    [one] => format!("this value is `{}`", self.called(one)),
                    all => format!("this value is one of {}", self.listed(all)),
                },
            };
            self.never_met(span, format!("`{name}` is never met here: {why}"));
        }
        let last = matched.parts.iter().position(|part| part.is_else);
        let all_have = match last {
            Some(last) => shared.parts[last].is_none(),
            None => shared.left.is_empty(),
        };
        let closed = Closed::Records { all_have };
        if let Some(at) = matched.of {
            self.of_written(at, matched, said.kinds, &closed, &shared.left);
        }
    }

    /// The texts by which the tests of the parts are to be made.
    fn told_apart(
        &self,
        number: u32,
        matched: &Matched,
        said: Said<'_>,
        shared: &Shared,
    ) -> Option<Told> {
        matched.tag?;
        let Of::Several(several) = &shared.of.of else {
            return None;
        };
        let may_be_none = said.kinds.has(Kind::None);
        let rest = several.rest.map(|rest| &several.all[rest]);
        let parts = matched.parts.iter();
        let parts = parts.map(|part| self.texts_for(part, shared, several, rest, may_be_none));
        Some(Told {
            number,
            tag: several.tag.clone(),
            may_be_none,
            parts: parts.collect(),
        })
    }

    /// The texts of the records of a part, or those of every other record where it has the one
    /// that takes each text which these have not.
    fn texts_for(
        &self,
        part: &MatchedPart,
        shared: &Shared,
        several: &Several,
        rest: Option<&Rc<Declaration>>,
        may_be_none: bool,
    ) -> (Vec<Value>, bool) {
        let named: Vec<&Rc<Declaration>> = part
            .cases
            .iter()
            .filter_map(|(_, case)| match case {
                CaseOf::Record(one) => Some(one),
                CaseOf::Written(_) => None,
            })
            .collect();
        let has_rest = rest.is_some_and(|rest| named.iter().any(|one| Rc::ptr_eq(rest, one)));
        let mut texts = Vec::new();
        let mut known = self.ahead.matches.borrow_mut();
        // Nothing is made of a file that is refused.
        if known.is_over() {
            return (texts, false);
        }
        let mut add = |one: &Rc<Declaration>| {
            if let Some(all) = texts_of(one, &several.tag).filter(|_| !known.is_over()) {
                known.asked += all.texts().map(weight).sum::<u64>();
                if !known.is_over() {
                    texts.extend(all.texts().map(Value::text));
                }
            }
        };
        if !has_rest {
            named.into_iter().for_each(add);
            return (texts, false);
        }
        let named: HashSet<_> = named.into_iter().map(Rc::as_ptr).collect();
        let others = read_of(&shared.of).iter();
        others
            .filter(|one| !named.contains(&Rc::as_ptr(one)))
            .for_each(&mut add);
        // The tag of `none` is `none`, which is no text of theirs either.
        if may_be_none {
            texts.push(Value::None);
        }
        (texts, true)
    }

    /// Tells of the parts with records, where the value was read by no declaration that names
    /// several, and gives whether there are such parts.
    fn not_read(&mut self, at: At, matched: &'l Matched) -> bool {
        let mut cases = matched.parts.iter().flat_map(|part| &part.cases);
        let first = cases.find_map(|(span, case)| match case {
            CaseOf::Record(one) => Some((*span, one)),
            CaseOf::Written(_) => None,
        });
        let Some((span, one)) = first else {
            return false;
        };
        if self.ahead.matches.borrow().is_over() {
            return true;
        }
        let name = self.called(one);
        let value = self.span(at).of(self.source);
        let is_name = !value.is_empty() && crate::token::is_word(value);
        let value = if value.len() < 60 { value } else { "VALUE" };
        let by = {
            let mut known = self.ahead.matches.borrow_mut();
            known.naming(&self.form.records, one).first().cloned()
        };
        let hint = match by.map(|by| self.called(&by)) {
            Some(by) if is_name => format!("read it first: `let {value} = {by}({value})`"),
            Some(by) => format!("read it first: `let x = {by}({value})`, and `match x`"),
            None => format!(
                "`record NAME = {name} | OTHER` declares that a value is one of these records, and `NAME({value})` reads it as one"
            ),
        };
        let message = format!(
            "`{name}` is a record, and nothing says that this value was read as one of several records"
        );
        self.tell(Code::BadKind, span, message, Some(hint));
        true
    }

    /// The written values of the parts, and the values that no part has. `left` has the records
    /// that no part names.
    fn of_written(
        &mut self,
        at: At,
        matched: &'l Matched,
        kinds: KindSet,
        closed: &Closed,
        left: &[Rc<Declaration>],
    ) {
        let mut met = HashSet::default();
        // How many of the texts that there may be have a part.
        let mut have = 0;
        let mut last = None;
        for part in &matched.parts {
            if part.is_else {
                last = Some(part.head);
                break;
            }
            for (span, case) in &part.cases {
                let CaseOf::Written(value) = case else {
                    continue;
                };
                let Some(key) = key(value) else { continue };
                if !met.insert(key) {
                    let shown = short(&shown(value));
                    let message = format!("`{shown}` is never met here: it stands before this");
                    self.never_met(*span, message);
                } else if !self.is_never(at, *span, value, closed, kinds)
                    && matches!(value, Value::Text(_))
                {
                    have += 1;
                }
            }
        }
        let has_bool = |truth: &bool| met.contains(&Key::Bool(*truth));
        let all_have = match closed {
            Closed::Not => false,
            Closed::Records { all_have } => *all_have,
            Closed::Texts(texts) => have == texts.len(),
            Closed::Bool => [true, false].iter().all(has_bool),
        };
        let lacks_none = kinds.has(Kind::None) && !met.contains(&Key::None);
        if let Some(head) = last {
            if all_have && !lacks_none {
                let message = "this `else` is never taken: every value has a part before it";
                self.never_met(head, message.to_owned());
            }
            return;
        }
        let mut lacks: Vec<String> = match closed {
            Closed::Not => return self.needs_else(matched),
            _ if all_have => Vec::new(),
            Closed::Records { .. } => left.iter().map(|one| self.called(one)).collect(),
            Closed::Texts(texts) => {
                let mut known = self.ahead.matches.borrow_mut();
                known.asked += texts.texts().map(weight).sum::<u64>();
                if known.is_over() {
                    return;
                }
                let left = texts.texts().filter(|text| !met.contains(&Key::Text(text)));
                left.map(|text| shown(&Value::text(text))).collect()
            }
            Closed::Bool => {
                let left = [true, false].into_iter().filter(|truth| !has_bool(truth));
                left.map(|truth| truth.to_string()).collect()
            }
        };
        if lacks_none {
            lacks.push("none".to_owned());
        }
        if !lacks.is_empty() {
            self.lacks(matched, &lacks);
        }
    }

    /// Whether the value is never this written one, which is told.
    fn is_never(
        &mut self,
        at: At,
        span: Span,
        value: &Value,
        closed: &Closed,
        kinds: KindSet,
    ) -> bool {
        let (is_none, others) = (matches!(value, Value::None), kinds.without(NONE));
        let never = match (closed, value) {
            // A pack may say of a value what it has, and give none.
            (Closed::Not, Value::None) => None,
            (_, Value::None) => (!kinds.has(Kind::None)).then_some(Never::IsThere),
            (Closed::Texts(texts), Value::Text(text)) if !texts.has_text(text.as_str()) => {
                Some(Never::OneOf(texts))
            }
            (_, Value::Int(_)) => (!others.meets(NUMBER)).then_some(Never::Kinds(others)),
            (_, Value::Num(num)) => {
                let is_whole = num.get().fract() == 0.0;
                let may = others.has(Kind::Num) || others.meets(INT) && is_whole;
                (!may).then_some(Never::Kinds(others))
            }
            (_, value) => (!others.has(value.kind())).then_some(Never::Kinds(others)),
        };
        // Of a value that may be `none` alone nothing is said, and it has no other part.
        let never = never.filter(|_| is_none || others != KindSet::EMPTY);
        let never = never.or_else(|| {
            let known = self.origin(at)?;
            known.never(value, &mut self.never.0)
        });
        if let Some(never) = &never {
            self.never_equal(span, value, never, Stands::Part, false);
        }
        never.is_some()
    }

    fn never_met(&mut self, span: Span, message: String) {
        self.tell_once(Found::warning(Code::NeverEqual, span, message));
    }

    /// A `match` whose value may be one that no part names.
    fn needs_else(&mut self, matched: &Matched) {
        let message = "this `match` needs an `else`: its value may be one that no part has";
        let hint = format!(
            "`{}` is the last part, and takes every other value",
            begins(matched, "else")
        );
        let (code, span) = (Code::MissingCase, matched.head);
        self.tell(code, span, message.to_owned(), Some(hint));
    }

    fn lacks(&mut self, matched: &Matched, lacks: &[String]) {
        let shown = listed_of(lacks.len(), lacks.iter().map(|one| short(one)));
        let message = format!("no part of this `match` has {shown}");
        let begins = lacks.iter().map(|one| begins(matched, &short(one)));
        let begins = listed_of(lacks.len(), begins);
        let hint = match lacks {
            [_] => format!("its part is written {begins}"),
            _ => format!("their parts are written {begins}"),
        };
        let about = About::lacking(lacks.to_vec(), matched.among_steps);
        let found = Found::error(Code::MissingCase, matched.head, message);
        self.tell_of(found, Some(hint), about);
    }

    /// A declared record as the file calls it.
    pub(super) fn called(&self, of: &Rc<Declaration>) -> String {
        let matches = self.form.matches.as_ref();
        let called = matches.and_then(|all| all.called.get(&Rc::as_ptr(whole_of(of))));
        called.map_or_else(|| of.name.as_str().to_owned(), |name| name.to_string())
    }

    fn listed(&self, all: &[Rc<Declaration>]) -> String {
        listed_of(all.len(), all.iter().map(|one| self.called(one)))
    }

    /// The written texts that a value is one of for certain: by the type of a parameter, or by
    /// that of a field that a declared record has read. What a pack says is no more than its
    /// word.
    fn texts(&self, at: At) -> Option<Rc<OneOf>> {
        let mut at = at;
        for _ in 0..FOLLOWED {
            match &self.form.nodes[at as usize] {
                Node::Let { then, .. } => at = *then,
                Node::Slot(slot) => {
                    let name = self.flow.name(at, *slot)?;
                    let Once::This(written) = self.origins().once[name as usize] else {
                        return None;
                    };
                    match self.flow.written[written as usize].write {
                        Write::Value(value) => at = value,
                        Write::Param(param) => {
                            let schema = param.schema.as_ref().filter(|_| !param.untyped)?;
                            let all = schema.one_of.as_ref()?;
                            let of = TextsOf::Param(std::ptr::from_ref(all));
                            return self
                                .texts_once(of, || all.texts().map(str::to_owned).collect());
                        }
                        _ => return None,
                    }
                }
                Node::Index { base, key } => {
                    let name = written_text(self.form, *key)?;
                    let said = self.of[*base as usize];
                    let Within::Parts(parts) = said.within else {
                        return None;
                    };
                    if said.kinds.without(NONE) != RECORD {
                        return None;
                    }
                    let of = TextsOf::Field(parts, name.into());
                    return self.texts_once(of, || {
                        let name = Text::new(name);
                        let all = self.ahead.shapes.records(parts).unwrap_or_default();
                        let mut texts = Vec::new();
                        for one in all.iter().flat_map(read_of) {
                            let Some(of) = texts_of(one, &name) else {
                                return Vec::new();
                            };
                            texts.extend(of.texts().map(str::to_owned));
                        }
                        texts
                    });
                }
                _ => return None,
            }
        }
        None
    }

    /// The texts that a type names, each once, which are looked for once for each type.
    /// Without any the value is not known to be a text of a type.
    fn texts_once(&self, of: TextsOf, find: impl FnOnce() -> Vec<String>) -> Option<Rc<OneOf>> {
        let mut known = self.ahead.matches.borrow_mut();
        if let Some(texts) = known.texts.get(&of) {
            return texts.clone();
        }
        let mut texts = find();
        known.asked += texts.iter().map(|text| weight(text)).sum::<u64>();
        let mut met = HashSet::default();
        texts.retain(|text| met.insert(text.clone()));
        let all = texts.into_iter().map(Json::Text).collect::<Vec<_>>();
        let all = (!all.is_empty()).then(|| Rc::new(OneOf::new(all)));
        known.texts.insert(of, all.clone());
        all
    }
}

/// How a part is written.
fn begins(matched: &Matched, what: &str) -> String {
    if matched.among_steps {
        format!("{what} {{ STEPS }}")
    } else {
        format!("{what} => VALUE")
    }
}

//! The records that a file declares, each ready to be read by, and the types that its heads
//! are written with (RFC 0017, "The language: records that a file declares").
//!
//! A declaration may name one that stands below it, or one of a file that is used. So the
//! declarations of a file are made in the order in which they need one another, and one that
//! holds itself, by any chain, is never made. Each is made once, and whoever names it holds
//! the same one: how much a file takes goes by its text, and not by what the text stands for.

use std::rc::Rc;

use super::Used;
use super::lower::description_of;
use crate::about::{About, Spot};
use crate::failure::{FailureCode, Fallible, Work};
use crate::finding::{Code, Found, Kept};
use crate::host::nearest_within;
use crate::ops::negative;
use crate::pack::{Kinds, Limits};
use crate::reads::{Declaration, Field, Reads, Refused};
use crate::span::Span;
use crate::tables::{HashMap, HashSet};
use crate::tree::{Declared, File, ItemKind, Key, Member, Name, Type, Value, ValueKind};
use crate::value::{List, Record, Text, Value as Data};

/// The most fields that a declared record has, with those of the records that it names,
/// counted wherever they are named.
const MOST_FIELDS: u64 = 1_000;

/// How deep types stand inside one another.
const DEEPEST: u32 = 64;

/// The most units that reading the values behind the `=` of a file's fields takes, together:
/// one for each element and for each field. A record that is written with one field may be
/// one of a thousand, so what they hold is not bounded by the text of the file. A value that
/// is written out whole has two bytes and more for each element, and passes it in no file of
/// the size that a place takes where it sets none.
const MOST_READ: u64 = 1_000_000;

/// The records that a file declares, by their names: those that could be made.
#[derive(Debug, Default)]
pub(crate) struct Records(HashMap<Box<str>, Rc<Declaration>>);

impl Records {
    /// The declared record with a name, unless something is wrong with it.
    pub(crate) fn get(&self, name: &str) -> Option<&Rc<Declaration>> {
        self.0.get(name)
    }

    /// Those that a file that uses this one has.
    pub(crate) fn given(&self) -> impl Iterator<Item = (&str, &Rc<Declaration>)> {
        let all = self.0.iter().map(|(name, of)| (&**name, of));
        all.filter(|(name, _)| !name.starts_with('_'))
    }

    /// What a type reads, or nothing where it names a record that is not there: that was
    /// told.
    pub(crate) fn reads(&self, kind: &Type, used: &[Used<'_>]) -> Option<Reads> {
        let own = |name: &str| self.0.get(name).cloned();
        reads(kind, &own, used)
    }
}

/// What a type takes that names no record and holds no other type.
fn alone(kind: &Type) -> Kinds {
    match kind {
        Type::Any => Kinds::ANY,
        Type::Text => Kinds::TEXT,
        Type::Int => Kinds::INTEGER,
        Type::Num => Kinds::NUM,
        Type::Duration => Kinds::DURATION,
        Type::Time => Kinds::TIME,
        Type::Bytes => Kinds::BYTES,
        Type::Bool => Kinds::BOOLEAN,
        Type::List | Type::Words | Type::ListOf(_) => Kinds::ARRAY,
        Type::Record | Type::Named(_) => Kinds::OBJECT,
        Type::OneOf(_) => Kinds::TEXT,
    }
}

fn reads(
    kind: &Type,
    own: &dyn Fn(&str) -> Option<Rc<Declaration>>,
    used: &[Used<'_>],
) -> Option<Reads> {
    Some(match kind {
        Type::ListOf(of) => Reads::List(Rc::new(reads(&of.0, own, used)?)),
        Type::Words => Reads::List(Rc::new(Reads::Of(Kinds::TEXT))),
        Type::OneOf(texts) => Reads::OneOf(texts.iter().map(|text| Text::new(&**text)).collect()),
        Type::Named(name) => Reads::Record(match &*name.words {
            [name] => own(&name.text)?,
            [file, name, ..] => {
                let (_, exports) = used.iter().find(|(name, _)| *name == &*file.text)?;
                exports.as_ref()?.records.get(&*name.text)?.clone()
            }
            [] => return None,
        }),
        kind => Reads::Of(alone(kind)),
    })
}

/// What a type reads that names no record.
pub(crate) fn reads_alone(kind: &Type) -> Reads {
    reads(kind, &|_| None, &[]).unwrap_or(Reads::Of(Kinds::ANY))
}

/// The name of a declared record that a type names, and where it is a list of one, the name
/// in that.
fn named(mut kind: &Type) -> Option<&Name> {
    loop {
        match kind {
            Type::ListOf(of) => kind = &of.0,
            Type::Named(name) => return Some(name),
            _ => return None,
        }
    }
}

/// The value that is written, as a declaration has it after a `=`. Nothing where one is
/// computed: of a declaration the reader of the text told that.
pub(crate) fn written(value: &Value) -> Option<Data> {
    Some(match &value.kind {
        ValueKind::None => Data::None,
        ValueKind::Bool(value) => Data::bool(*value),
        ValueKind::Int(int) => Data::Int(*int),
        ValueKind::Num(num) => Data::Num(*num),
        ValueKind::Duration(duration) => Data::Duration(*duration),
        ValueKind::Text { text, .. } => Data::text(&**text),
        ValueKind::Bytes(bytes) => Data::bytes(bytes.to_vec()),
        ValueKind::Negative(of) => negative(&written(of)?).ok()?,
        ValueKind::List(elements) => {
            let elements = elements.iter().map(written);
            Data::List(List::new(elements.collect::<Option<Vec<_>>>()?))
        }
        ValueKind::Record(fields) => {
            let mut record = Record::default();
            for field in fields {
                let (Key::Word(name) | Key::Text(name)) = &field.key else {
                    return None;
                };
                record.set(Text::new(&*name.text), written(&field.value)?);
            }
            Data::Record(record)
        }
        _ => return None,
    })
}

/// Whether each list and each record of a value that is written has no more in it than the
/// place takes.
fn fits(value: &Data, work: &Work) -> Fallible<()> {
    match value {
        Data::List(list) => {
            work.list_fits(list.len())?;
            list.iter().try_for_each(|element| fits(element, work))
        }
        Data::Record(record) => {
            work.list_fits(record.len())?;
            record.iter().try_for_each(|(_, value)| fits(value, work))
        }
        _ => Ok(()),
    }
}

/// The value behind the `=` of a field or of a parameter, as its type reads it, or nothing
/// where it stays as it is written.
pub(crate) fn read_default(
    reads: &Reads,
    written: &Data,
    work: &mut Work,
) -> Result<Option<Data>, Refused> {
    fits(written, work)?;
    reads.read(written, work)
}

/// What reads the values behind the `=` in a file, by the limits of the place.
pub(crate) fn reader_of_defaults(limits: Limits) -> Work {
    Work::new(Some(MOST_READ), limits)
}

/// The records that a file declares, and what is wrong with them and with the types of its
/// heads, kept with what was found before. `used` are the files that it uses: nothing is
/// told of one that was not read. `near` is the work that is left for the nearest names.
pub(crate) fn declared(
    file: &File,
    source: &str,
    limits: Limits,
    used: &[Used<'_>],
    found: Vec<Found>,
    near: &mut u64,
) -> (Records, Vec<Found>) {
    let mut making = Making {
        source,
        used,
        all: Vec::new(),
        at: HashMap::default(),
        comments: HashMap::default(),
        records: Records::default(),
        work: reader_of_defaults(limits),
        near,
        found: Kept::of(found),
    };
    for item in &file.items {
        // Where a name is given twice, which is told, the first has it.
        if let ItemKind::Record(declared) = &item.kind
            && !making.at.contains_key(&*declared.name.text)
        {
            making.at.insert(&declared.name.text, making.all.len());
            making.comments.insert(&declared.name.text, &item.comment);
            making.all.push(declared);
        }
    }
    let left = making.in_order();
    making.cycles(&left);
    for item in &file.items {
        let params = match &item.kind {
            ItemKind::Function(function) => &function.params,
            ItemKind::Action(action) => &action.params,
            _ => continue,
        };
        for param in params {
            if let Some((kind, span)) = &param.kind {
                making.names_one(kind);
                let reads = making.records.reads(kind, used);
                if reads.is_some_and(|reads| reads.depth() > DEEPEST) {
                    let message =
                        format!("types stand more than {DEEPEST} deep inside one another");
                    making.found.keep(Found::syntax(*span, message));
                }
            }
        }
    }
    (making.records, making.found.in_order())
}

/// The warning of a field that is written where a declaration reads the record, which has
/// none of that name and so drops it. `left` is the work that is left for the nearest names.
pub(crate) fn no_field(name: &str, span: Span, of: &Declaration, left: &mut u64) -> Found {
    let message = format!(
        "`{}` declares no field `{}`, and drops it",
        of.name.as_str(),
        name
    );
    let known = of.fields.iter().map(|field| field.name.as_str());
    let near = nearest_within(name, known, left);
    Found::warning(Code::NoField, span, message)
        .nearest(near)
        .about(About::named_in(name, of.name.as_str()))
}

struct Making<'a> {
    source: &'a str,
    used: &'a [Used<'a>],
    /// The declarations of the file, and where each name stands among them.
    all: Vec<&'a Declared>,
    at: HashMap<&'a str, usize>,
    /// The comment lines above each.
    comments: HashMap<&'a str, &'a [Span]>,
    records: Records,
    /// What reads the values behind the `=`: all of them count together.
    work: Work,
    near: &'a mut u64,
    found: Kept,
}

impl<'a> Making<'a> {
    /// The declarations of the file that one names itself, one for each field that does.
    fn needs(&self, declared: &'a Declared) -> impl Iterator<Item = usize> {
        let names = declared
            .fields
            .iter()
            .filter_map(|field| named(&field.kind.0));
        names.filter_map(|name| match &*name.words {
            [name] => self.at.get(&*name.text).copied(),
            _ => None,
        })
    }

    /// Makes each declaration once those that it names are made, and gives those that are
    /// left: they stand in a cycle, or name one that does.
    fn in_order(&mut self) -> HashSet<usize> {
        let mut waits: Vec<usize> = vec![0; self.all.len()];
        let mut users: Vec<Vec<usize>> = vec![Vec::new(); self.all.len()];
        for (at, declared) in self.all.iter().enumerate() {
            for needs in self.needs(declared) {
                waits[at] += 1;
                users[needs].push(at);
            }
        }
        let mut ready: Vec<usize> = (0..self.all.len()).filter(|at| waits[*at] == 0).collect();
        // The first of the text is made first, so that what is told stands in its order.
        ready.reverse();
        while let Some(at) = ready.pop() {
            self.make(self.all[at]);
            for &user in &users[at] {
                waits[user] -= 1;
                if waits[user] == 0 {
                    ready.push(user);
                }
            }
        }
        (0..self.all.len()).filter(|at| waits[*at] > 0).collect()
    }

    fn make(&mut self, declared: &'a Declared) {
        let mut fields = Vec::with_capacity(declared.fields.len());
        for field in &declared.fields {
            self.names_one(&field.kind.0);
            let Some(reads) = self.records.reads(&field.kind.0, self.used) else {
                continue;
            };
            let default = self.default(declared, field, &reads);
            fields.push(Field {
                name: Text::new(&*field.name.text),
                reads,
                default,
                description: description_of(self.source, &field.comment),
            });
        }
        // One that lacks a field would tell of the field where it is used.
        if fields.len() < declared.fields.len() {
            return;
        }
        let name = &declared.name;
        let above = self.comments.get(&*name.text).copied();
        let description = description_of(self.source, above.unwrap_or_default());
        let made = Declaration::new(Text::new(&*name.text), description, fields);
        let message = if made.size() > MOST_FIELDS {
            format!(
                "`{}` has {} fields, with those of the records that it names, and the most are {MOST_FIELDS}",
                name.text,
                made.size()
            )
        } else if made.depth() > DEEPEST {
            format!(
                "the types of `{}` stand {} deep inside one another, and the most is {DEEPEST}",
                name.text,
                made.depth()
            )
        } else {
            self.records.0.insert(name.text.clone(), Rc::new(made));
            return;
        };
        let hint =
            "a field of the type `record` or `list` takes what a declaration would go on with";
        self.found
            .keep(Found::syntax(name.span, message).hint(hint));
    }

    /// The value after the `=` of a field, as its type reads it.
    fn default(&mut self, declared: &Declared, field: &Member, reads: &Reads) -> Option<Data> {
        let value = field.default.as_ref()?;
        let written = written(value)?;
        if matches!(written, Data::None) {
            return Some(written);
        }
        self.undeclared(value, reads);
        let was_over = self.work.units() > MOST_READ;
        let refused = match read_default(reads, &written, &mut self.work) {
            Ok(made) => return Some(made.unwrap_or(written)),
            Err(refused) => refused,
        };
        let (field, record) = (&*field.name.text, &*declared.name.text);
        let of = Spot::Named(record);
        let found = match refused {
            Refused::Misfit(misfit) => {
                let (message, about) =
                    misfit.said(&Spot::Of(field, &of), &FailureCode::BadArguments);
                Found::error(Code::BadArguments, value.span, message).about(about)
            }
            // The first that has more says it for those behind it.
            Refused::Failed(_) if was_over => return Some(written),
            Refused::Failed(_) if self.work.units() > MOST_READ => {
                let message = format!(
                    "the values after `=` in the declarations of a file have at most {MOST_READ} elements and fields, as their types read them, and with that of `{field}` of `{record}` these have more"
                );
                Found::error(Code::Limit, value.span, message)
            }
            Refused::Failed(failure) => {
                let message = format!(
                    "the value after `=` of `{field}` of `{record}`: {}",
                    failure.message
                );
                Found::error(Code::Limit, value.span, message)
            }
        };
        self.found.keep(found);
        // The field has a value, though it cannot be had: it is told of here, and not where
        // the record is used.
        Some(written)
    }

    /// Tells of the fields of a value that is written which its type drops as it reads them.
    fn undeclared(&mut self, value: &Value, reads: &Reads) {
        match (&value.kind, reads) {
            (ValueKind::List(elements), Reads::List(of)) => {
                for element in elements {
                    self.undeclared(element, of);
                }
            }
            (ValueKind::Record(fields), Reads::Record(of)) => {
                for field in fields {
                    let (Key::Word(name) | Key::Text(name)) = &field.key else {
                        continue;
                    };
                    match of.field(&name.text) {
                        Some(declared) => self.undeclared(&field.value, &declared.reads),
                        None => {
                            let found = no_field(&name.text, name.span, of, self.near);
                            self.found.keep(found);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// Tells of a type that names a record of a used file which that does not give. Of one of
    /// this file the reader of the text told.
    fn names_one(&mut self, kind: &Type) {
        let Some(name) = named(kind) else { return };
        let [file, of, ..] = &*name.words else { return };
        let used = self.used.iter().find(|(name, _)| *name == &*file.text);
        let Some((_, exports)) = used else {
            let message = format!(
                "`{}` is no type: no file is used as `{}`",
                name.text(),
                file.text
            );
            let hint = format!(
                "`use \"FILE.cotl\" as {}` at the head of the file",
                file.text
            );
            self.found
                .keep(Found::syntax(name.span(), message).hint(hint));
            return;
        };
        // A file that was not read is not checked here.
        let Some(exports) = exports else { return };
        // Of one that has an error it was told at the `use`.
        if exports.records.contains_key(&*of.text) || exports.form.is_none() {
            return;
        }
        let known: Vec<String> = exports
            .records
            .keys()
            .map(|of| format!("{}.{of}", file.text))
            .collect();
        let known = known.iter().map(String::as_str);
        let near = nearest_within(&name.text(), known, self.near);
        let message = if of.text.starts_with('_') {
            format!(
                "`{}` is the own record of the file that `{}` names, and is not taken from it",
                of.text, file.text
            )
        } else {
            format!(
                "the file that `{}` names declares no record `{}`",
                file.text, of.text
            )
        };
        self.found
            .keep(Found::syntax(name.span(), message).nearest(near));
    }

    /// Tells of the declarations that hold themselves, each cycle once.
    fn cycles(&mut self, left: &HashSet<usize>) {
        for at in 0..self.all.len() {
            if left.contains(&at) {
                let fields = &self.all[at].fields;
                fields
                    .iter()
                    .for_each(|field| self.names_one(&field.kind.0));
            }
        }
        // Which walk came by first, for each that was come by.
        let mut met: HashMap<usize, usize> = HashMap::default();
        for start in 0..self.all.len() {
            let (mut at, mut walk) = (start, Vec::new());
            while left.contains(&at) && !met.contains_key(&at) {
                met.insert(at, start);
                walk.push(at);
                let next = self.needs(self.all[at]).find(|needs| left.contains(needs));
                let Some(next) = next else { break };
                at = next;
            }
            // It came back to one of its own.
            let Some(from) = walk.iter().position(|before| *before == at) else {
                continue;
            };
            let mut cycle = walk.split_off(from);
            let first = cycle.iter().enumerate().min_by_key(|(_, at)| **at);
            let first = first.map_or(0, |(place, _)| place);
            cycle.rotate_left(first);
            let names = cycle.iter().chain(cycle.first());
            let names: Vec<&str> = names.map(|at| &*self.all[*at].name.text).collect();
            let by = if names.len() > 8 {
                format!("{} → …", names[..8].join(" → "))
            } else {
                names.join(" → ")
            };
            let name = &self.all[cycle[0]].name;
            let message = format!("the record `{}` holds itself: {by}", name.text);
            let hint = "a tree goes on in a field of the type `record` or `list`";
            self.found
                .keep(Found::error(Code::Cycle, name.span, message).hint(hint));
        }
    }
}

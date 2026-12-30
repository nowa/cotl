//! What the types of a file take, and what a value becomes that is read by one of them
//! (RFC 0017, "The language: records that a file declares").
//!
//! A type that only says a kind takes a value as it is. A declared record has the fields
//! that it says, in its order, whatever the value had: one that is left out has the value
//! after its `=`, and one that is not declared is dropped. So a value that is read may be
//! made anew, at any depth, and one that has all of it already stays the same.
//!
//! A declaration is held once, however many fields and parameters name it. Both what runs a
//! file for an engine and what the engine is held against read by this.

use std::fmt::Write as _;
use std::rc::Rc;

use crate::about::{self, About, Spot, Step};
use crate::failure::{Failure, FailureCode, Fallible, Work};
use crate::functions::{KindSet, read_base64};
use crate::json::{Json, write_text};
use crate::names::{kinds_taken, taken};
use crate::pack::Kinds;
use crate::time;
use crate::value::{Duration, List, Names, Record, Text, Value};

/// What a type takes.
#[derive(Clone, Debug)]
pub(crate) enum Reads {
    /// A value of these kinds, as it is.
    Of(Kinds),
    /// One of these texts.
    OneOf(Rc<[Text]>),
    /// `[TYPE]`: a list whose elements each fit the type.
    List(Rc<Self>),
    /// What a declared record reads.
    Record(Rc<Declaration>),
}

/// A record that a file declares.
#[derive(Debug)]
pub(crate) struct Declaration {
    pub(crate) name: Text,
    /// The comment lines directly above it.
    pub(crate) description: Vec<String>,
    pub(crate) fields: Vec<Field>,
    /// The names of the fields, which the records that it gives hold together.
    names: Rc<Names>,
    /// How many fields it has, with those of the records that it names, counted wherever
    /// they are named.
    size: u64,
    /// How deep types stand inside one another in it.
    depth: u32,
}

/// A field of a declared record.
#[derive(Debug)]
pub(crate) struct Field {
    pub(crate) name: Text,
    pub(crate) reads: Reads,
    /// The value after its `=`, as its type reads it. Without one the field is needed.
    pub(crate) default: Option<Value>,
    /// The comment lines directly above it.
    pub(crate) description: Vec<String>,
}

/// Why a value is not read.
pub(crate) enum Refused {
    /// It does not fit.
    Misfit(Box<Misfit>),
    /// Reading it passed a limit of the place.
    Failed(Box<Failure>),
}

/// What of a value does not fit, and where that lies in it.
#[derive(Debug)]
pub(crate) struct Misfit {
    /// The way to it, the innermost part first.
    way: Vec<Part>,
    why: Why,
}

/// A part of the way to a value inside another.
#[derive(Clone, Debug)]
pub(crate) enum Part {
    Field(Text),
    At(usize),
}

#[derive(Clone, Debug)]
enum Why {
    /// It is of another kind than those that are taken.
    Kind(Kinds, KindSet),
    /// It is a text, and none of these.
    OneOf(Rc<[Text]>),
    /// It has not got this field.
    Lacks(Text),
}

type Read = Result<Option<Value>, Refused>;

impl From<Box<Failure>> for Refused {
    fn from(failure: Box<Failure>) -> Self {
        Self::Failed(failure)
    }
}

impl Refused {
    #[cold]
    fn of(why: Why) -> Self {
        let way = Vec::new();
        Self::Misfit(Box::new(Misfit { way, why }))
    }

    #[cold]
    fn kind(takes: Kinds, value: &Value) -> Self {
        Self::of(Why::Kind(takes, KindSet::one(value.kind())))
    }

    /// The same of the value that has the part.
    #[cold]
    fn inside(mut self, part: Part) -> Self {
        if let Self::Misfit(misfit) = &mut self {
            misfit.way.push(part);
        }
        self
    }
}

impl Reads {
    /// The kinds that it takes, whatever stands in the value.
    pub(crate) const fn kinds(&self) -> Kinds {
        match self {
            Self::Of(kinds) => *kinds,
            Self::OneOf(_) => Kinds::TEXT,
            Self::List(_) => Kinds::ARRAY,
            Self::Record(_) => Kinds::OBJECT,
        }
    }

    /// How many fields the declared records in it have.
    pub(crate) fn size(&self) -> u64 {
        match self {
            Self::Of(_) | Self::OneOf(_) => 0,
            Self::List(of) => of.size(),
            Self::Record(of) => of.size,
        }
    }

    /// How deep types stand inside one another in it.
    pub(crate) fn depth(&self) -> u32 {
        match self {
            Self::Of(_) | Self::OneOf(_) => 0,
            Self::List(of) => of.depth() + 1,
            Self::Record(of) => of.depth,
        }
    }

    /// What a value becomes, or nothing where it stays as it is. What is read counts its
    /// units before it is looked at, so the count does not say which part did not fit.
    pub(crate) fn read(&self, value: &Value, work: &mut Work) -> Read {
        match self {
            Self::Of(kinds) if kinds.meets(Kinds::of_value(value)) => Ok(None),
            Self::Of(kinds) => Err(Refused::kind(*kinds, value)),
            Self::OneOf(texts) => match value {
                Value::Text(text) if texts.contains(text) => Ok(None),
                Value::Text(_) => Err(Refused::of(Why::OneOf(texts.clone()))),
                _ => Err(Refused::kind(Kinds::TEXT, value)),
            },
            Self::List(of) => match value {
                Value::List(list) => of.read_each(list, work),
                _ => Err(Refused::kind(Kinds::ARRAY, value)),
            },
            Self::Record(of) => of.read(value, work),
        }
    }

    /// What a parameter of the type becomes that is given a value, or nothing where it is the
    /// value. What does not fit is `bad_arguments`.
    pub(crate) fn given(
        &self,
        value: &Value,
        at: &Spot<'_>,
        work: &mut Work,
    ) -> Fallible<Option<Value>> {
        self.read(value, work).map_err(|refused| match refused {
            Refused::Failed(failure) => failure,
            Refused::Misfit(misfit) => misfit.failure(at, FailureCode::BadArguments),
        })
    }

    /// The elements of a list, each read by this.
    fn read_each(&self, list: &List, work: &mut Work) -> Read {
        work.count(list.len() as u64)?;
        let mut made: Option<Vec<Value>> = None;
        for (at, element) in list.iter().enumerate() {
            let read = self
                .read(element, work)
                .map_err(|refused| refused.inside(Part::At(at)))?;
            match (&mut made, read) {
                (None, None) => {}
                (None, Some(new)) => {
                    let mut all = Vec::with_capacity(list.len());
                    all.extend(list.iter().take(at).cloned());
                    all.push(new);
                    made = Some(all);
                }
                (Some(all), new) => all.push(new.unwrap_or_else(|| element.clone())),
            }
        }
        let Some(made) = made else { return Ok(None) };
        work.list_fits(made.len())?;
        Ok(Some(Value::List(List::new(made))))
    }

    /// What a host gives in its place. A host has its values from JSON as a rule, which has no
    /// durations, no times and no bytes: for a duration a number is its seconds, for a time a
    /// text is one of RFC 3339, and for bytes a text has them in base64. Anything else stays
    /// what it is, and is held to the type. Nothing where the whole stays as it is.
    pub(crate) fn given_by_host(&self, value: &Value) -> Option<Value> {
        match (self, value) {
            (Self::Of(kinds), _) => plain_from_host(*kinds, value),
            (Self::OneOf(_), _) => None,
            (Self::List(of), Value::List(list)) => {
                let mut made: Option<Vec<Value>> = None;
                for (at, element) in list.iter().enumerate() {
                    if let Some(new) = of.given_by_host(element) {
                        made.get_or_insert_with(|| list.iter().cloned().collect())[at] = new;
                    }
                }
                Some(Value::List(List::new(made?)))
            }
            (Self::Record(of), Value::Record(record)) => {
                let mut made: Option<Record> = None;
                for field in &of.fields {
                    let given = record.get(&field.name);
                    if let Some(new) = given.and_then(|given| field.reads.given_by_host(given)) {
                        made.get_or_insert_with(|| record.clone())
                            .set(field.name.clone(), new);
                    }
                }
                made.map(Value::Record)
            }
            (Self::List(_) | Self::Record(_), _) => None,
        }
    }
}

/// What a host gives for a value of these kinds: see [`Reads::given_by_host`].
pub(crate) fn plain_from_host(kinds: Kinds, value: &Value) -> Option<Value> {
    let takes = |kind, not| kinds.has(kind) && !kinds.meets(not);
    match value {
        Value::Int(seconds) if takes(Kinds::DURATION, Kinds::NUM) => {
            let micros = seconds.checked_mul(1_000_000)?;
            Some(Value::Duration(Duration(micros)))
        }
        Value::Num(seconds) if takes(Kinds::DURATION, Kinds::NUM) => {
            let micros = (seconds.get() * 1e6).round();
            // The bounds are powers of two, so each is exact as a `f64`.
            let is_in = (-(2f64.powi(63))..2f64.powi(63)).contains(&micros);
            is_in.then_some(Value::Duration(Duration(micros as i64)))
        }
        Value::Text(text) if takes(Kinds::TIME, Kinds::TEXT) => {
            time::read(text.as_str().trim()).map(Value::Time)
        }
        Value::Text(text) if takes(Kinds::BYTES, Kinds::TEXT) => {
            read_base64(text.as_str(), false).ok().map(Value::bytes)
        }
        _ => None,
    }
}

impl Declaration {
    pub(crate) fn new(name: Text, description: Vec<String>, fields: Vec<Field>) -> Self {
        let names = Names::of(fields.iter().map(|field| field.name.clone()));
        let size = fields.iter().fold(0, |sum: u64, field| {
            sum.saturating_add(1 + field.reads.size())
        });
        let depth = fields.iter().map(|field| field.reads.depth()).max();
        Self {
            name,
            description,
            fields,
            names,
            size,
            depth: depth.unwrap_or(0) + 1,
        }
    }

    pub(crate) fn field(&self, name: &str) -> Option<&Field> {
        self.names.place_of(name).map(|at| &self.fields[at])
    }

    pub(crate) fn size(&self) -> u64 {
        self.size
    }

    pub(crate) fn depth(&self) -> u32 {
        self.depth
    }

    /// What a value becomes that is read by it: see [`Reads::read`].
    fn read(&self, value: &Value, work: &mut Work) -> Read {
        let Value::Record(record) = value else {
            return Err(Refused::kind(Kinds::OBJECT, value));
        };
        work.count(self.fields.len() as u64)?;
        let mut made: Option<Vec<Value>> = None;
        // A record that has these fields and no others, in this order, may stay as it is.
        if !record.has_names(&self.names) {
            made = Some(Vec::with_capacity(self.fields.len()));
        }
        for (at, field) in self.fields.iter().enumerate() {
            let given = match &made {
                None => Some(record.value(at)),
                Some(_) => record.get(&field.name),
            };
            let new = field.read(given, work)?;
            match (&mut made, new) {
                (None, None) => {}
                (None, Some(new)) => {
                    // What was looked at before it stays as it is, and what follows is
                    // looked for by its name.
                    let mut all = Vec::with_capacity(self.fields.len());
                    all.extend((0..at).map(|at| record.value(at).clone()));
                    all.push(new);
                    made = Some(all);
                }
                (Some(all), new) => all.push(match (new, given) {
                    (Some(new), _) => new,
                    (None, Some(given)) => given.clone(),
                    (None, None) => Value::None,
                }),
            }
        }
        let Some(made) = made else { return Ok(None) };
        work.list_fits(made.len())?;
        Ok(Some(Value::Record(Record::of_names(
            self.names.clone(),
            made,
        ))))
    }

    /// `NAME(x)`: what the value becomes, or nothing where it stays as it is.
    pub(crate) fn call(&self, value: &Value, work: &mut Work) -> Fallible<Option<Value>> {
        let misfit = match self.read(value, work) {
            Ok(read) => return Ok(read),
            Err(Refused::Failed(failure)) => return Err(failure),
            Err(Refused::Misfit(misfit)) => misfit,
        };
        let code = match value {
            Value::None => FailureCode::NotThere,
            _ => FailureCode::BadInput,
        };
        Err(misfit.failure(&Spot::Named(self.name.as_str()), code))
    }
}

impl Field {
    /// The value of the field where the record has this one, or nothing where it has the
    /// value as it is to be.
    fn read(&self, given: Option<&Value>, work: &mut Work) -> Read {
        match (given, &self.default) {
            // One that is `none` is as one that is not there.
            (None | Some(Value::None), Some(default)) => Ok(match (given, default) {
                (Some(_), Value::None) => None,
                _ => Some(default.clone()),
            }),
            (None, None) => Err(Refused::of(Why::Lacks(self.name.clone()))),
            (Some(given), _) => self
                .reads
                .read(given, work)
                .map_err(|refused| refused.inside(Part::Field(self.name.clone()))),
        }
    }
}

impl Misfit {
    /// A value of kinds that a type does not take. `way` leads to it, its innermost part last.
    pub(crate) fn of_kind(mut way: Vec<Part>, takes: Kinds, given: KindSet) -> Self {
        way.reverse();
        let why = Why::Kind(takes, given);
        Self { way, why }
    }

    /// A text that is none of those that a type takes.
    pub(crate) fn of_one(mut way: Vec<Part>, texts: &Rc<[Text]>) -> Self {
        way.reverse();
        let why = Why::OneOf(texts.clone());
        Self { way, why }
    }

    /// A record that has not got a field that is needed.
    pub(crate) fn lacks(mut way: Vec<Part>, name: Text) -> Self {
        way.reverse();
        let why = Why::Lacks(name);
        Self { way, why }
    }

    /// The same of a value that lies further in, at the end of a way.
    pub(crate) fn after(&self, way: &[Part]) -> Self {
        let mut all = self.way.clone();
        all.extend(way.iter().rev().cloned());
        Self {
            way: all,
            why: self.why.clone(),
        }
    }

    /// The kinds that are taken there, where the kind is the matter.
    pub(crate) const fn takes(&self) -> Option<Kinds> {
        match self.why {
            Why::Kind(takes, _) => Some(takes),
            Why::OneOf(_) | Why::Lacks(_) => None,
        }
    }

    #[cold]
    fn failure(&self, at: &Spot<'_>, code: FailureCode) -> Box<Failure> {
        let (message, about) = self.said(at, &code);
        Failure::by_language(code, message).about(about)
    }

    /// The sentence, and what it is made of. `at` is what read the value.
    pub(crate) fn said(&self, at: &Spot<'_>, code: &FailureCode) -> (String, About) {
        let place = self.place();
        let about = self.way.iter().rev().fold(at.about(), |about, part| {
            about.further(match part {
                Part::Field(name) => Step::Field(name.as_str().to_owned()),
                Part::At(_) => Step::Element,
            })
        });
        match &self.why {
            Why::Kind(takes, given) => {
                let takes_kind = taken(*takes);
                let message = if place.is_empty() {
                    format!("{at} takes {takes_kind}, and this is {given}")
                } else {
                    let read = json_has_none(*takes).filter(|_| *code == FailureCode::BadInput);
                    let read = read.map(|read| format!(". {read}")).unwrap_or_default();
                    format!("{at}: `{place}` is {given}, and takes {takes_kind}{read}")
                };
                let about = about.is(about::Why::Kind);
                (message, about.of_kinds(kinds_taken(*takes), *given))
            }
            Why::OneOf(texts) => {
                let mut shown = String::new();
                for (at, text) in texts.iter().enumerate() {
                    shown.push_str(match at {
                        0 => "",
                        at if at + 1 == texts.len() => " or ",
                        _ => ", ",
                    });
                    write_text(&mut shown, text.as_str());
                }
                let message = if place.is_empty() {
                    format!("{at} is {shown}, and this is another text")
                } else {
                    format!("{at}: `{place}` is another text than {shown}")
                };
                let texts = texts
                    .iter()
                    .map(|text| Json::Text(text.as_str().to_owned()));
                (message, about.of_one(texts.collect()))
            }
            Why::Lacks(name) => {
                let name = name.as_str();
                let message = if place.is_empty() {
                    format!("{at} needs the field `{name}`")
                } else {
                    format!("{at}: `{place}` needs the field `{name}`")
                };
                let about = about.further(Step::Field(name.to_owned()));
                (message, about.is(about::Why::Missing))
            }
        }
    }

    /// Where the value lies, as a file reads it: `assets[3].size`.
    fn place(&self) -> String {
        let mut place = String::new();
        for part in self.way.iter().rev() {
            match part {
                Part::At(at) => {
                    let _ = write!(place, "[{at}]");
                }
                Part::Field(name) if crate::token::is_word(name.as_str()) => {
                    if !place.is_empty() {
                        place.push('.');
                    }
                    place.push_str(name.as_str());
                }
                Part::Field(name) => {
                    place.push('[');
                    write_text(&mut place, name.as_str());
                    place.push(']');
                }
            }
        }
        place
    }
}

/// What to do about a field of a type that no JSON has, where a declaration asks for one.
pub(crate) fn json_has_none(takes: Kinds) -> Option<&'static str> {
    Some(match takes {
        Kinds::TIME => "JSON has no times: declare it `text`, and read it with `time.parse`",
        Kinds::DURATION => "JSON has no durations: declare it `num`, and multiply it by `1s`",
        Kinds::BYTES => "JSON has no bytes: declare it `text`, and read it with `base64.decode`",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::Limits;

    fn field(name: &str, reads: Reads, default: Option<Value>) -> Field {
        Field {
            name: Text::new(name),
            reads,
            default,
            description: Vec::new(),
        }
    }

    fn named(name: &str, fields: Vec<Field>) -> Declaration {
        Declaration::new(Text::new(name), Vec::new(), fields)
    }

    fn record(fields: &[(&str, Value)]) -> Record {
        let mut record = Record::default();
        for (name, value) in fields {
            record.set(Text::new(*name), value.clone());
        }
        record
    }

    /// `one { n: int, t: text = "x" }` and `many { of: [one], all: list = [] }`.
    fn declared() -> (Rc<Declaration>, Rc<Declaration>) {
        let int = Reads::Of(Kinds::INTEGER);
        let text = Reads::Of(Kinds::TEXT);
        let fields = vec![
            field("n", int, None),
            field("t", text, Some(Value::text("x"))),
        ];
        let one = Rc::new(named("one", fields));
        let list = Value::List(List::new(Vec::new()));
        let fields = vec![
            field("of", Reads::List(Rc::new(Reads::Record(one.clone()))), None),
            field("all", Reads::Of(Kinds::ARRAY), Some(list)),
        ];
        (one, Rc::new(named("many", fields)))
    }

    /// A value that has all of a declaration is not made anew, whatever stands in it, and of
    /// one that has not only the parts are made that change.
    #[test]
    fn what_fits_already_stays_the_same_value() {
        let (one, many) = declared();
        let mut work = Work::new(None, Limits::default());
        let whole = record(&[("n", Value::Int(1)), ("t", Value::text("a"))]);
        let whole = Value::Record(whole);
        assert!(one.call(&whole, &mut work).expect("it fits").is_none());
        let of = Value::List(List::new(vec![whole.clone(); 3]));
        let all = Value::List(List::new(vec![Value::None]));
        let fits = record(&[("of", of.clone()), ("all", all)]);
        let read = many.call(&Value::Record(fits), &mut work);
        assert!(read.expect("it fits").is_none());

        let read = many.call(&Value::Record(record(&[("of", of.clone())])), &mut work);
        let Ok(Some(Value::Record(read))) = read else {
            panic!("a record that is made")
        };
        let (Some(Value::List(got)), Value::List(given)) = (read.get(&"of".into()), &of) else {
            panic!("the list")
        };
        assert!(got.is_the_same(given), "the list is the one that was given");
    }

    /// A field that may be left out and is `none` has what it is to have.
    #[test]
    fn a_field_that_is_none_and_may_be_makes_nothing_anew() {
        let fields = vec![field("n", Reads::Of(Kinds::INTEGER), Some(Value::None))];
        let of = named("may", fields);
        let mut work = Work::new(None, Limits::default());
        let none = Value::Record(record(&[("n", Value::None)]));
        assert!(of.call(&none, &mut work).expect("it fits").is_none());
    }

    /// What is made anew has no more elements and no more fields than its place lets it.
    #[test]
    fn what_is_made_is_held_to_the_limit_of_a_list() {
        let (one, many) = declared();
        let limits = |list| Limits {
            list,
            ..Limits::default()
        };
        let short = Value::Record(record(&[("n", Value::Int(1))]));
        let three = Value::List(List::new(vec![short.clone(); 3]));
        let of_three = Value::Record(record(&[("of", three)]));
        for (declared, value, most) in [(&one, &short, 2), (&many, &of_three, 3)] {
            let made = |list| declared.call(value, &mut Work::new(None, limits(list)));
            assert!(made(most).is_ok(), "{most}");
            let failure = made(most - 1).expect_err("it is longer");
            assert_eq!(failure.code, FailureCode::Limit, "{most}");
        }
    }

    /// The names of what a declaration gives, and the value of a field that is left out, are
    /// held once.
    #[test]
    fn what_a_declaration_gives_holds_its_names_with_it() {
        let (one, _) = declared();
        let mut work = Work::new(None, Limits::default());
        let given = Value::Record(record(&[("n", Value::Int(1))]));
        let mut read = || match one.call(&given, &mut work) {
            Ok(Some(Value::Record(read))) => read,
            other => panic!("{other:?}"),
        };
        let (first, second) = (read(), read());
        assert!(first.holds_names(&one.names) && second.holds_names(&one.names));
        let (Some(one), Some(other)) = (first.get(&"t".into()), second.get(&"t".into())) else {
            panic!("a field that was left out")
        };
        assert!(one.equals(other));
    }
}

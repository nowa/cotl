//! What a host declares in data: packs and places (RFC 0017, "Packs" and "Places").
//!
//! A pack says what a host has, a place where it takes cotl and what it mounts there.
//! Both are JSON. What is wrong in them is the host's mistake and not a file's, so it is
//! told with the path to it in the data, for the person who writes the host.

use crate::tables::HashSet;
use crate::value::Value;
use std::borrow::Cow;
use std::fmt;

use crate::about::Spot;
use crate::failure::Fallible;
use crate::fits::{Misfit, Taker};
use crate::hosts::{Address, Hosts};
use crate::json::Json;
use crate::listed::Listed;
use crate::one_of::OneOf;
use crate::parse::NEVER;
use crate::token::is_word;
use std::fmt::Write as _;

/// How many members a schema has before they are also kept in the order of their names:
/// fewer are found sooner by going through them.
const FEW: usize = 32;

mod not_held;
mod not_read;
mod range;

pub use not_held::NotHeld;
use not_held::is_base64;
pub use not_read::UnreadField;
pub(crate) use range::Range;

/// A list of facts, actions and events that a host declares.
#[derive(Clone, Debug, PartialEq)]
pub struct Pack {
    pub(crate) name: String,
    pub(crate) version: i64,
    pub(crate) facts: Vec<Fact>,
    pub(crate) actions: Vec<Action>,
    pub(crate) events: Vec<Event>,
    /// The command of the program that does its actions, for a host that starts it:
    /// empty where the pack names none.
    pub(crate) program: Vec<String>,
    /// The JSON that it was read from: its entries are printed as they were written,
    /// with every field that this reader passes over.
    pub(crate) source: Written,
}

/// The JSON that a pack was read from.
#[derive(Clone, Debug)]
pub(crate) enum Written {
    /// The object, as the reader took it.
    Read(Json),
    /// The text, for a pack that a program holds ready ([`crate::ready`]). No start
    /// reads it: it is read where the entries of the pack are printed.
    Kept(&'static str),
}

impl Written {
    /// The object.
    pub(crate) fn json(&self) -> Cow<'_, Json> {
        match self {
            Self::Read(json) => Cow::Borrowed(json),
            Self::Kept(text) => Cow::Owned(
                Json::read(text).expect("a pack that is held ready was read from this text"),
            ),
        }
    }
}

/// The two are the same where they are the same object, however each is held.
impl PartialEq for Written {
    fn eq(&self, other: &Self) -> bool {
        self.json() == other.json()
    }
}

/// The words of a description, or the name of a member. Those of a pack that a program holds
/// ready stay where the program has them, so a start copies none of them.
pub(crate) type Words = Cow<'static, str>;

/// Something that a file may read.
#[derive(Clone, Debug, PartialEq)]
pub struct Fact {
    /// Its name, or that of a family: `var.*`, which is every name with one word in
    /// place of the `*`.
    pub(crate) name: String,
    pub(crate) description: Words,
    /// What its value is.
    pub(crate) kind: Schema,
    /// For a fact with arguments, what they are: an object.
    pub(crate) params: Option<Schema>,
    pub(crate) effect: Effects,
    /// Whether it gives its elements one at a time, to a `for` among steps.
    pub(crate) stream: bool,
    /// Whether it reads something that the run holds, as its input: no use of a call
    /// with `parallel` reaches it.
    pub(crate) of_run: bool,
    /// Whether its value depends on the file that the use is written in: the host is asked
    /// with the name of that file.
    pub(crate) of_file: bool,
    /// For a stream, whether the host asks a program or the source of its events for it, as
    /// for an action. [`crate::Host::new`] says so.
    pub(crate) is_asked_for: bool,
}

/// What a use of a fact or of an action does or reads outside the file, in the words
/// of the host.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Effects {
    /// What every use does.
    pub(crate) every: Vec<String>,
    /// What only a use with an argument does: the places of parameters among those of
    /// the entry, in that order, each with its words. A parameter without such words is
    /// not here.
    pub(crate) with: Vec<(u32, Vec<String>)>,
    /// Whether the pack says what every use does. Of an action whose pack does not,
    /// nobody knows what a use does: [`Action::does`].
    pub(crate) is_said: bool,
}

impl Effects {
    fn read(node: &Node<'_, '_>) -> Read<Self> {
        let mut with = Vec::new();
        if let Some(params) = node.get("params")
            && let Some(properties) = params.get("properties")
        {
            for ((_, property), at) in properties.members().zip(0u32..) {
                let words = property.texts("effect")?;
                if !words.is_empty() {
                    with.push((at, words));
                }
            }
        }
        Ok(Self {
            every: node.texts("effect")?,
            with,
            is_said: node.get("effect").is_some(),
        })
    }

    /// The words of a use with these arguments, by their names: those of the entry, and
    /// then those of the arguments in the order of the parameters, each word once.
    pub(crate) fn of_use<'n>(
        &self,
        params: Option<&Schema>,
        given: impl Iterator<Item = &'n str>,
    ) -> Vec<String> {
        let mut words = self.every.clone();
        let (Some(params), false) = (params, self.with.is_empty()) else {
            return words;
        };
        let given: HashSet<&str> = given.collect();
        for (at, more) in &self.with {
            if given.contains(&*params.properties[*at as usize].0) {
                for word in more {
                    if !words.contains(word) {
                        words.push(word.clone());
                    }
                }
            }
        }
        words
    }

    /// The words of a parameter, by its place among those of the entry.
    pub(crate) fn of_parameter(&self, at: usize) -> &[String] {
        let mut with = self.with.iter();
        with.find(|(place, _)| *place as usize == at)
            .map_or(&[], |(_, words)| words)
    }
}

/// Something that a file may use in a step.
#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub(crate) name: String,
    pub(crate) description: Words,
    pub(crate) params: Schema,
    /// The argument that may be written first, without its name.
    pub(crate) main: Option<String>,
    /// What it gives. With the schema that no value fits, the action always fails.
    pub(crate) gives: Schema,
    pub(crate) effect: Effects,
    /// Whether it works on something that the run holds, as a program that the run
    /// started: no action of the file that a call with `parallel` uses reaches it.
    pub(crate) of_run: bool,
    /// Whether a run may wait for its host at a use. With `false` in the pack the host
    /// does the action at once.
    pub(crate) waits: bool,
    /// Whether the host asks a program or the source of its events for it, over a pipe that
    /// it has alone: a use in another thread could not. [`crate::Host::new`] says so.
    pub(crate) is_asked_for: bool,
}

impl Action {
    /// What a use with these arguments does, by their names, and `None` where the pack
    /// does not say it: an action does something, so that such a use is listed as one of
    /// which it is not known what it does.
    pub(crate) fn does<'n>(&self, given: impl Iterator<Item = &'n str>) -> Option<Vec<String>> {
        let of_use = || self.effect.of_use(Some(&self.params), given);
        self.effect.is_said.then(of_use)
    }
}

/// Something that a rule may hear.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub(crate) name: String,
    pub(crate) description: Words,
    /// What the record `event` holds.
    pub(crate) fields: Schema,
    /// The written value that a rule may put after the event's name.
    pub(crate) asked_for: Option<Schema>,
    pub(crate) answers: Vec<Answer>,
    pub(crate) combine: Combine,
    /// The seconds for which the host waits for answers.
    pub(crate) within: Option<f64>,
    /// The field that lists what has changed since the last such event: where an event
    /// would be passed over, its elements wait for the run to end, up to as many as a list
    /// may have.
    pub(crate) gathers: Option<String>,
}

/// An answer that an event takes.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub(crate) name: String,
    pub(crate) params: Schema,
    pub(crate) main: Option<String>,
}

/// How the answers of several rules to one event are joined.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Combine {
    /// The first rule's answer.
    First,
    /// The answer that stands earliest in this list wins, and among the rules that give
    /// it, the first.
    Order(Vec<String>),
}

/// Where a host takes cotl, with the level and the packs that it mounts there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub(crate) name: String,
    pub(crate) level: u8,
    pub(crate) packs: Listed,
    /// The names of those packs that are mounted, each a name or a beginning with `*`
    /// after it. Without it, all.
    pub(crate) only: Option<Listed>,
    pub(crate) keeps: bool,
    /// Whether its runs may wait for a time or for a change.
    pub(crate) waits: bool,
    pub(crate) units: Option<u64>,
    pub(crate) calls: Option<u64>,
    pub(crate) parallel: u32,
    pub(crate) limits: Limits,
    /// Those of its packs that are sources: the events and the actions of each are
    /// mounted, and of its facts those that are streams. No place that is read names one.
    pub(crate) sources: Vec<String>,
    /// What few places have, in a box of its own.
    pub(crate) rare: Option<Box<Rare>>,
}

/// What few places have.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Rare {
    /// The hosts that an address of a file may have, where the place names them.
    pub(crate) hosts: Option<Hosts>,
    /// What a host adds where a fact of a source is missing: why it took the pack for
    /// that of a source, and what makes it another.
    pub(crate) taken_for_source: Option<String>,
    /// Those of its packs whose actions a program does, which the host starts for a
    /// run: the actions of each are mounted, of its facts those that are streams, and none
    /// of its events. No place that is read names one.
    pub(crate) programs: Vec<String>,
    /// The actions of the packs that a host left out, each with why.
    pub(crate) gave_way: Vec<(String, String)>,
}

/// The limits of a place, in bytes and in counts (RFC 0017, "The language: limits").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Limits {
    /// The bytes of a text.
    pub text: u64,
    /// The bytes of a file of cotl.
    pub file: u64,
    /// The elements of a list, and the fields of a record.
    pub list: u64,
    /// How deep the functions and the actions of a file stand inside one another.
    pub depth: u32,
    /// The bytes that a place that keeps holds for one file.
    pub kept: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            text: 1 << 20,
            file: 1 << 20,
            list: 100_000,
            depth: 64,
            kept: 16 << 20,
        }
    }
}

/// The types of JSON that a value may have by a schema, as a set.
///
/// Between a value and JSON a duration is a number and a time is a text, so `number`
/// and `string` take them as well. A parameter of a head of a file is of the language
/// alone, and its set is of the values themselves: `num` takes no duration, and `text`
/// no time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kinds(u16);

impl Kinds {
    /// `null`
    pub const NULL: Self = Self(1);
    /// `boolean`
    pub const BOOLEAN: Self = Self(1 << 1);
    /// `integer`
    pub const INTEGER: Self = Self(1 << 2);
    /// `number`, which an integer also is, and a duration as its seconds.
    pub const NUMBER: Self = Self(1 << 8 | 1 << 3 | 1 << 2);
    /// `string`, which a time also is as it is written. Bytes are none: a schema says of a
    /// text that it stands for some.
    pub const STRING: Self = Self(1 << 7 | 1 << 4);
    /// `array`
    pub const ARRAY: Self = Self(1 << 5);
    /// `object`
    pub const OBJECT: Self = Self(1 << 6);
    /// Every type.
    pub const ANY: Self = Self(0x3ff);
    /// No type.
    pub const NONE: Self = Self(0);

    /// Whether every type of `other` is in this set.
    pub const fn has(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// A number with a part after its point, which no `integer` is.
    pub(crate) const FRACTION: Self = Self(1 << 3);
    /// An `int` or a `num`, and no duration.
    pub(crate) const NUM: Self = Self(1 << 3 | 1 << 2);
    /// A text that is no time.
    pub(crate) const TEXT: Self = Self(1 << 4);
    /// A time.
    pub(crate) const TIME: Self = Self(1 << 7);
    /// A duration.
    pub(crate) const DURATION: Self = Self(1 << 8);
    /// Bytes: a `string` whose `contentEncoding` is `base64`.
    pub const BYTES: Self = Self(1 << 9);

    /// Whether the two sets share a type.
    pub(crate) const fn meets(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    pub(crate) const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    pub(crate) const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// The number that holds the set: how [`crate::ready`] writes a set down.
    pub(crate) const fn bits(self) -> u16 {
        self.0
    }

    /// The set that a number of [`Self::bits`] holds.
    pub(crate) const fn of_bits(bits: u16) -> Self {
        Self(bits)
    }

    /// What a value of the language is, as one kind of a set.
    pub(crate) const fn of_value(value: &Value) -> Self {
        match value {
            Value::None => Self::NULL,
            Value::Bool(_) => Self::BOOLEAN,
            Value::Int(_) => Self::INTEGER,
            Value::Num(_) => Self::FRACTION,
            Value::Duration(_) => Self::DURATION,
            Value::Text(_) => Self::TEXT,
            Value::Time(_) => Self::TIME,
            Value::Bytes(_) => Self::BYTES,
            Value::List(_) => Self::ARRAY,
            Value::Record(_) => Self::OBJECT,
        }
    }

    /// The type of a value of JSON.
    fn of(value: &Json) -> Self {
        match value {
            Json::Null => Self::NULL,
            Json::Bool(_) => Self::BOOLEAN,
            Json::Int(_) => Self::INTEGER,
            Json::Num(_) => Self::FRACTION,
            Json::Text(_) => Self::STRING,
            Json::List(_) => Self::ARRAY,
            Json::Object(_) => Self::OBJECT,
        }
    }

    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "null" => Self::NULL,
            "boolean" => Self::BOOLEAN,
            "integer" => Self::INTEGER,
            "number" => Self::NUMBER,
            "string" => Self::STRING,
            "array" => Self::ARRAY,
            "object" => Self::OBJECT,
            _ => return None,
        })
    }
}

/// The part of JSON Schema, draft 2020-12, that the checker reads. A keyword that it
/// does not know is passed over, so a value that it cannot judge is checked at use.
#[derive(Clone, Debug, PartialEq)]
pub struct Schema {
    pub(crate) kinds: Kinds,
    /// The members that an object may have, in the order of the schema.
    pub(crate) properties: Vec<(Words, Schema)>,
    /// The places of those members in the order of their names, once there are more than
    /// a few: an action of a host may take thousands of arguments, and a use that gives
    /// many asks for each by its name. It is a list and no table of names, since a host
    /// makes a hundred schemas at each start, and nearly all of them have few members.
    pub(crate) by_name: Option<Box<[u32]>>,
    pub(crate) required: Vec<String>,
    /// Whether an object has no members but those of `properties`.
    pub(crate) closed: bool,
    /// What each element of an array is.
    pub(crate) items: Option<Box<Schema>>,
    /// The values that it may be, by `enum` or `const`.
    pub(crate) one_of: Option<Box<OneOf>>,
    /// The numbers that it takes, by `minimum` and `maximum`: a duration as its
    /// seconds. They say nothing of a value of another type.
    pub(crate) numbers: Option<Box<Range>>,
    /// How many elements an array has, by `minItems` and `maxItems`.
    pub(crate) elements: Option<Box<Range>>,
    pub(crate) description: Option<Words>,
    /// What few schemas say. A host makes a hundred schemas at each start, so what most of
    /// them do not have takes one word of each.
    pub(crate) seldom: Option<Box<Seldom>>,
}

/// What few schemas say.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Seldom {
    /// The `format`, as `date-time` for a text that is a time.
    pub(crate) format: Option<Box<str>>,
    /// The `default`: of an argument, the value that stands for one that a use leaves out.
    pub(crate) default: Option<Json>,
    /// The hosts that it may have where it is an address, by the place that its pack is
    /// mounted at.
    pub(crate) hosts: Option<Hosts>,
}

impl Seldom {
    /// What a schema says of these, in a box of its own where it says anything.
    pub(crate) fn of(format: Option<Box<str>>, default: Option<Json>) -> Option<Box<Self>> {
        (format.is_some() || default.is_some()).then(|| {
            Box::new(Self {
                format,
                default,
                hosts: None,
            })
        })
    }
}

impl Schema {
    /// The schema that every value fits.
    pub(crate) const fn any() -> Self {
        Self {
            kinds: Kinds::ANY,
            properties: Vec::new(),
            by_name: None,
            required: Vec::new(),
            closed: false,
            items: None,
            one_of: None,
            numbers: None,
            elements: None,
            description: None,
            seldom: None,
        }
    }

    /// The schema of an object without members, as the arguments of an action that takes none.
    fn nothing() -> Self {
        Self {
            kinds: Kinds::OBJECT,
            closed: true,
            ..Self::any()
        }
    }

    /// Its `format`, as `date-time` for a text that is a time.
    pub(crate) fn format(&self) -> Option<&str> {
        self.seldom.as_ref()?.format.as_deref()
    }

    /// Whether a text by it is an address.
    pub(crate) fn is_address(&self) -> bool {
        self.format() == Some("uri")
    }

    /// The hosts that such an address may have, where the place names them.
    pub(crate) fn hosts(&self) -> Option<&Hosts> {
        self.seldom.as_ref()?.hosts.as_ref()
    }

    /// Whether it has an address that is held to the hosts of the place.
    pub(crate) fn names_hosts(&self) -> bool {
        self.hosts().is_some()
            || self
                .properties
                .iter()
                .any(|(_, property)| property.names_hosts())
            || self.items.as_ref().is_some_and(|items| items.names_hosts())
    }

    /// Gives each address in it the hosts that it may have.
    pub(crate) fn reaches(&mut self, hosts: &Hosts) {
        if self.is_address()
            && let Some(seldom) = &mut self.seldom
        {
            seldom.hosts = Some(hosts.clone());
        }
        for (_, property) in &mut self.properties {
            property.reaches(hosts);
        }
        if let Some(items) = &mut self.items {
            items.reaches(hosts);
        }
    }

    /// Its `default`: of an argument, the value that stands for one that a use leaves out.
    pub(crate) fn default(&self) -> Option<&Json> {
        self.seldom.as_ref()?.default.as_ref()
    }

    /// Whether every value of these kinds fits it.
    pub(crate) fn takes_all_of(&self, kinds: Kinds) -> bool {
        let has_more = !self.properties.is_empty()
            || !self.required.is_empty()
            || self.closed
            || self.items.is_some()
            || self.one_of.is_some()
            || (self.numbers.is_some() && kinds.meets(Kinds::NUMBER))
            || (self.elements.is_some() && kinds.meets(Kinds::ARRAY))
            || self.format().is_some();
        self.kinds.has(kinds) && !has_more
    }

    /// Whether every value fits it.
    pub(crate) fn takes_all(&self) -> bool {
        self.takes_all_of(Kinds::ANY)
    }

    /// Whether no value fits it, as `false` and `{"enum": []}`.
    pub(crate) fn fits_nothing(&self) -> bool {
        self.kinds == Kinds::NONE || self.one_of.as_ref().is_some_and(|all| all.is_empty())
    }

    /// The schema of a member, where the schema names it.
    pub fn property(&self, name: &str) -> Option<&Self> {
        Some(&self.member(name)?.1)
    }

    /// The same with the name, as the schema holds it.
    #[inline]
    pub(crate) fn member(&self, name: &str) -> Option<&(Words, Self)> {
        let member = |at: u32| &self.properties[at as usize];
        let Some(by_name) = &self.by_name else {
            return self.properties.iter().find(|(of, _)| of == name);
        };
        let found = by_name.binary_search_by(|&at| (*member(at).0).cmp(name));
        Some(member(by_name[found.ok()?]))
    }

    /// A schema with these members: they are found by their names from here on.
    pub(crate) fn with_properties(mut self, properties: Vec<(Words, Self)>) -> Self {
        self.by_name = (properties.len() > FEW).then(|| {
            let mut by_name: Vec<u32> = (0u32..).take(properties.len()).collect();
            by_name.sort_unstable_by_key(|&at| &*properties[at as usize].0);
            by_name.into()
        });
        self.properties = properties;
        self
    }

    /// The types of JSON that a value may have by it. Of alternatives that it writes
    /// with `anyOf` or `oneOf`, these are their types together, and no more of them
    /// is read.
    pub const fn kinds(&self) -> Kinds {
        self.kinds
    }

    /// The members that it names, in its order: of the arguments of an action, their
    /// names.
    pub fn properties(&self) -> impl ExactSizeIterator<Item = &str> {
        self.properties.iter().map(|(name, _)| &**name)
    }

    /// The members that an object must have.
    pub fn required(&self) -> &[String] {
        &self.required
    }

    /// Whether an object has no members but those that it names.
    pub const fn is_closed(&self) -> bool {
        self.closed
    }

    /// Why a value does not fit it, in a sentence, or nothing where it fits as far as
    /// the language reads schemas: the judgment that a use in a file is held to, for
    /// a host that takes the arguments of an action from elsewhere, as from a command
    /// line. The sentence names what takes the value by `taker`.
    pub fn refuses(&self, value: &Value, taker: Taker<'_>) -> Option<Misfit> {
        let judged = |at: &Spot<'_>| crate::fits::refuses(self, value, at);
        match taker {
            Taker::Named(name) => judged(&Spot::Named(name)),
            Taker::Parameter { name, of } => judged(&Spot::Of(name, &Spot::Named(of))),
            Taker::Fact(name) => judged(&Spot::Said {
                words: &format!("the fact `{name}`"),
                name,
            }),
        }
    }

    /// The value of a fact of this type that has no value now: the empty value of the
    /// type, `none` where the type takes that, and the first of the values of a type
    /// that names its values. It is what an example reads of a fact that it is not
    /// given, and what a host gives where it has nothing to read the fact from.
    #[must_use]
    pub fn empty(&self) -> Value {
        crate::examples::empty(self)
    }

    /// Whether a value of this type is a time: a text with the `format`
    /// `date-time`, which a host gives as a moment.
    #[must_use]
    pub fn is_time(&self) -> bool {
        self.kinds.has(Kinds::STRING) && self.format() == Some("date-time")
    }
}

/// What is wrong in a pack or in a place.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct DataError {
    /// Where in the data, as `actions[0].params.properties.text`, or nothing for the whole.
    pub at: String,
    /// What is wrong there.
    pub message: String,
}

impl DataError {
    /// What a host itself finds wrong in a pack or a place, and where in it.
    pub fn new(at: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            at: at.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for DataError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.at.is_empty() {
            write!(f, "{}", self.message)
        } else {
            write!(f, "{}: {}", self.at, self.message)
        }
    }
}

impl std::error::Error for DataError {}

type Read<T> = Result<T, DataError>;

impl Pack {
    /// Reads a pack from its JSON.
    pub fn from_json(text: &str) -> Result<Self, DataError> {
        let json = Json::read(text).map_err(|error| DataError {
            at: String::new(),
            message: error.to_string(),
        })?;
        let node = Node {
            value: &json,
            from: None,
        };
        node.object()?;
        let name = node.need("pack")?.word()?.to_owned();
        let version = match node.get("version") {
            Some(version) => version.count()? as i64,
            None => 0,
        };
        let facts = node.each("facts", Fact::read)?;
        // A family has every name with one word in place of its `*`: no other fact
        // of the pack has one of them.
        for (at, fact) in facts.iter().enumerate() {
            let Some((beginning, _)) = fact.name.rsplit_once('.') else {
                continue;
            };
            let family = facts.iter().find(|other| other.family() == Some(beginning));
            if let Some(family) = family
                && fact.family().is_none()
            {
                return Err(DataError {
                    at: format!("facts[{at}]"),
                    message: format!(
                        "`{}` is a name of the family `{}`, which stands in `facts` as well",
                        fact.name, family.name
                    ),
                });
            }
        }
        let actions = node.each("actions", Action::read)?;
        let events = node.each("events", Event::read)?;
        Ok(Self {
            name,
            version,
            facts,
            actions,
            events,
            program: program_of(&node)?,
            source: Written::Read(json),
        })
    }

    /// Its name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The number that the host raises when an entry changes its meaning.
    pub fn version(&self) -> i64 {
        self.version
    }

    /// The command of the program that does its actions, as its file writes it: the
    /// program and its arguments. A host that starts no program for a pack passes it
    /// over.
    pub fn program(&self) -> Option<&[String]> {
        (!self.program.is_empty()).then_some(self.program.as_slice())
    }
}

/// The command in the field `program` of a pack: a list of texts that names a program.
fn program_of(node: &Node<'_, '_>) -> Read<Vec<String>> {
    let Some(program) = node.get("program") else {
        return Ok(Vec::new());
    };
    let words = program.list()?;
    if words.is_empty() {
        return program.fail("`program` is a command, and names a program first");
    }
    let mut command = Vec::with_capacity(words.len());
    for (at, word) in words.iter().enumerate() {
        let text = word.text()?;
        if at == 0 && text.is_empty() {
            return word.fail("the first text of `program` names a program, and is empty");
        }
        if text.contains('\0') {
            return word.fail("a word of a command holds no byte of zero");
        }
        command.push(text.to_owned());
    }
    Ok(command)
}

impl Fact {
    /// Whether an argument must be given to it. A fact that takes arguments and needs none is
    /// read by its name alone as well.
    pub(crate) fn needs_arguments(&self) -> bool {
        let params = self.params.as_ref();
        params.is_some_and(|params| !params.required.is_empty())
    }

    /// Of a family, the words before its `*`: `var` of `var.*`.
    pub(crate) fn family(&self) -> Option<&str> {
        self.name.strip_suffix(".*")
    }

    fn read(node: &Node<'_, '_>) -> Read<Self> {
        let params = node
            .get("params")
            .map(|params| arguments_schema(&params))
            .transpose()?;
        let fact = Self {
            name: node.need("name")?.fact_name()?.to_owned(),
            description: node.description()?,
            kind: node
                .get("type")
                .map_or(Ok(Schema::any()), |kind| Schema::read(&kind))?,
            params,
            effect: Effects::read(node)?,
            stream: node
                .get("stream")
                .map_or(Ok(false), |stream| stream.bool())?,
            of_run: node
                .get("of_run")
                .map_or(Ok(false), |of_run| of_run.bool())?,
            of_file: node
                .get("of_file")
                .map_or(Ok(false), |of_file| of_file.bool())?,
            is_asked_for: false,
        };
        match fact.of_file {
            true if fact.params.is_some() => node.fail("`of_file` is for a fact without `params`"),
            true if fact.stream => node.fail("`of_file` is for a fact that is no stream"),
            _ => Ok(fact),
        }
    }
}

impl Action {
    fn read(node: &Node<'_, '_>) -> Read<Self> {
        let params = node
            .get("params")
            .map_or(Ok(Schema::nothing()), |params| arguments_schema(&params))?;
        let main = main_of(node, &params)?;
        Ok(Self {
            name: node.need("name")?.name(true)?.to_owned(),
            description: node.description()?,
            params,
            main,
            gives: node
                .get("gives")
                .map_or(Ok(Schema::any()), |gives| Schema::read(&gives))?,
            effect: Effects::read(node)?,
            of_run: node
                .get("of_run")
                .map_or(Ok(false), |of_run| of_run.bool())?,
            waits: node.get("waits").map_or(Ok(true), |waits| waits.bool())?,
            is_asked_for: false,
        })
    }
}

impl Event {
    fn read(node: &Node<'_, '_>) -> Read<Self> {
        let answers = node.each("answers", |answer| {
            let params = answer
                .get("params")
                .map_or(Ok(Schema::nothing()), |params| arguments_schema(&params))?;
            // An answer is a record with its name in the field `answer`.
            if params.property("answer").is_some() {
                return answer.fail(
                    "no parameter of an answer is named `answer`: an answer is a record with its name in that field",
                );
            }
            let main = main_of(answer, &params)?;
            Ok(Answer {
                name: answer.need("name")?.word()?.to_owned(),
                params,
                main,
            })
        })?;
        let combine = match node.get("combine") {
            None => Combine::First,
            Some(combine) => match combine.value {
                Json::Text(first) if first == "first" => Combine::First,
                Json::List(_) => {
                    let mut order = Vec::new();
                    for name in combine.list()? {
                        let text = name.text()?;
                        if !answers.iter().any(|answer| answer.name == text) {
                            return name.fail(format!("`{text}` is no answer of this event"));
                        }
                        order.push(text.to_owned());
                    }
                    Combine::Order(order)
                }
                _ => {
                    return combine
                        .fail("`combine` is \"first\", or a list of the names of the answers");
                }
            },
        };
        let fields = node
            .get("fields")
            .map_or(Ok(Schema::any()), |fields| object_schema(&fields))?;
        let gathers = node.get("gathers");
        let gathers = gathers.map(|gathers| {
            let field = gathers.text()?;
            if fields.property(field).is_none_or(|of| of.kinds != Kinds::ARRAY) {
                return gathers.fail("`gathers` is the name of a field of the event that is a list");
            }
            if !answers.is_empty() {
                return gathers.fail(
                    "an event that takes answers does not gather: each of its askers waits for its own",
                );
            }
            Ok(field.to_owned())
        });
        Ok(Self {
            name: node.need("name")?.name(false)?.to_owned(),
            description: node.description()?,
            fields,
            gathers: gathers.transpose()?,
            asked_for: node
                .get("asked_for")
                .map(|asked| Schema::read(&asked))
                .transpose()?,
            answers,
            combine,
            within: node
                .get("within")
                .map(|within| within.number())
                .transpose()?,
        })
    }
}

/// A schema that must be one of an object, as the arguments of an action are.
fn object_schema(node: &Node<'_, '_>) -> Read<Schema> {
    let schema = Schema::read(node)?;
    if schema.kinds != Kinds::OBJECT {
        return node.fail(
            "a JSON Schema of an object was expected: {\"type\": \"object\", \"properties\": {…}}",
        );
    }
    Ok(schema)
}

/// The schema of what an action, an answer or a fact is given. It takes the arguments
/// that the schema names, so one that names none says that there are none.
fn arguments_schema(node: &Node<'_, '_>) -> Read<Schema> {
    let mut schema = object_schema(node)?;
    schema.closed |= node.get("additionalProperties").is_none();
    Ok(schema)
}

/// The argument that may be written first, which must be one of the parameters.
fn main_of(node: &Node<'_, '_>, params: &Schema) -> Read<Option<String>> {
    let Some(main) = node.get("main") else {
        return Ok(None);
    };
    let name = main.text()?;
    if params.property(name).is_none() {
        return main.fail(format!("`{name}` is none of the `properties` of `params`"));
    }
    Ok(Some(name.to_owned()))
}

impl Schema {
    fn read(node: &Node<'_, '_>) -> Read<Self> {
        match node.value {
            Json::Bool(true) => return Ok(Self::any()),
            Json::Bool(false) => {
                return Ok(Self {
                    kinds: Kinds::NONE,
                    ..Self::any()
                });
            }
            Json::Object(_) => {}
            other => {
                return node.fail(format!(
                    "a JSON Schema is an object, `true` or `false`, and this is {}",
                    other.kind()
                ));
            }
        }
        let mut schema = Self::any();
        if let Some(kind) = node.get("type") {
            schema.kinds = match kind.value {
                Json::Text(_) => kind.kind()?,
                Json::List(_) => {
                    let mut kinds = Kinds::NONE;
                    for kind in kind.list()? {
                        kinds = kinds.with(kind.kind()?);
                    }
                    kinds
                }
                _ => return kind.fail("`type` is the name of a type, or a list of such names"),
            };
        } else if let Some(alternatives) = node.get("anyOf").or_else(|| node.get("oneOf")) {
            // Of alternatives only their types are read.
            let mut kinds = Kinds::NONE;
            for alternative in alternatives.list()? {
                kinds = kinds.with(Self::read(&alternative)?.kinds);
            }
            schema.kinds = kinds;
        }
        if let Some(properties) = node.get("properties") {
            properties.object()?;
            // Each member as it comes: it is not looked for by its name again.
            let mut read = Vec::new();
            for (name, property) in properties.members() {
                read.push((name.to_owned().into(), Self::read(&property)?));
            }
            schema = schema.with_properties(read);
            if node.get("type").is_none() {
                schema.kinds = Kinds::OBJECT;
            }
        }
        if let Some(required) = node.get("required") {
            for name in required.list()? {
                let text = name.text()?;
                if schema.property(text).is_none() {
                    return name.fail(format!(
                        "`{text}` is required and is none of the `properties`"
                    ));
                }
                schema.required.push(text.to_owned());
            }
        }
        // An object has the members that its schema names, unless it says that it takes
        // others. One that names none is any record, as the type of a value; for the
        // arguments of an action see `arguments_schema`.
        schema.closed = match node.get("additionalProperties") {
            None => !schema.properties.is_empty(),
            Some(more) => matches!(more.value, Json::Bool(false)),
        };
        if let Some(items) = node.get("items") {
            schema.items = Some(Box::new(Self::read(&items)?));
        }
        if let Some(values) = node.get("enum") {
            let values = values.list()?;
            let values = values.iter().map(|value| value.value.clone());
            schema.one_of = Some(Box::new(OneOf::new(values.collect())));
        } else if let Some(value) = node.get("const") {
            schema.one_of = Some(Box::new(OneOf::new(vec![value.value.clone()])));
        }
        // A schema that names its values and no type has the types of those values:
        // `{"enum": ["linux", "macos"]}` is a text, and never none.
        if let Some(values) = &schema.one_of
            && schema.kinds == Kinds::ANY
            && ["type", "anyOf", "oneOf"]
                .iter()
                .all(|keyword| node.get(keyword).is_none())
        {
            schema.kinds = values
                .iter()
                .fold(Kinds::NONE, |kinds, value| kinds.with(Kinds::of(value)));
        }
        schema.numbers = Range::of_number(node)?;
        schema.elements = Range::of_count(node)?;
        if let Some(description) = node.get("description") {
            schema.description = Some(description.text()?.to_owned().into());
        }
        let format = match node.get("format") {
            Some(format) => Some(format.text()?.into()),
            None => None,
        };
        let default = node.get("default").map(|default| default.value.clone());
        schema.seldom = Seldom::of(format, default);
        // It speaks of a text: what else the schema takes, it takes still.
        if node
            .get("contentEncoding")
            .is_some_and(|of| is_base64(of.value))
            && schema.kinds.meets(Kinds::STRING)
        {
            schema.kinds = schema.kinds.without(Kinds::STRING).with(Kinds::BYTES);
        }
        Ok(schema)
    }
}

impl Place {
    /// The units that a run may count, where the place limits them.
    #[must_use]
    pub fn units(&self) -> Option<u64> {
        self.units
    }

    /// The uses of actions of packs that a run may make, where the place limits them.
    #[must_use]
    pub fn calls(&self) -> Option<u64> {
        self.calls
    }

    /// Reads a place from its JSON.
    pub fn from_json(text: &str) -> Result<Self, DataError> {
        let json = Json::read(text).map_err(|error| DataError {
            at: String::new(),
            message: error.to_string(),
        })?;
        let node = Node {
            value: &json,
            from: None,
        };
        node.object()?;
        let level = node.need("level")?;
        let level = match level.value {
            Json::Int(level @ 1..=3) => *level as u8,
            _ => return level.fail("`level` is 1, 2 or 3"),
        };
        let mut limits = Limits::default();
        if let Some(given) = node.get("limits") {
            given.object()?;
            for (name, limit) in given.members() {
                match name {
                    "text" => limits.text = limit.count()?,
                    "file" => limits.file = limit.count()?,
                    "list" => limits.list = limit.count()?,
                    "kept" => limits.kept = limit.count()?,
                    "depth" => limits.depth = limit.count()?.min(u64::from(u32::MAX)) as u32,
                    _ => {}
                }
            }
        }
        let place = Self {
            name: node.need("place")?.word()?.to_owned(),
            level,
            packs: node.texts("packs")?.into(),
            only: match node.get("only") {
                Some(only) => {
                    let names = only.list()?;
                    let names = names.iter().map(|name| name.pattern());
                    Some(names.collect::<Result<Vec<_>, _>>()?.into())
                }
                None => None,
            },
            keeps: node.get("keeps").map_or(Ok(false), |keeps| keeps.bool())?,
            waits: node.get("waits").map_or(Ok(true), |waits| waits.bool())?,
            units: node.get("units").map(|units| units.count()).transpose()?,
            calls: node.get("calls").map(|calls| calls.count()).transpose()?,
            parallel: match node.get("parallel") {
                Some(parallel) => match parallel.count()? {
                    most @ 1..=4_294_967_295 => most as u32,
                    _ => return parallel.fail("`parallel` is a whole number, 1 or more"),
                },
                None => 1,
            },
            limits,
            sources: Vec::new(),
            rare: hosts_of(&node)?,
        };
        // Only a place for scripts may leave its work without a limit.
        if place.level < 3 && place.units.is_none() {
            return node.fail(format!(
                "a place of level {level} sets `units`: only a place of level 3 may leave it out"
            ));
        }
        if place.level == 2 && place.calls.is_none() {
            return node
                .fail("a place of level 2 sets `calls`: only a place of level 3 may leave it out");
        }
        Ok(place)
    }

    /// Its name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// How much of the language it takes: 1, 2 or 3.
    pub fn level(&self) -> u8 {
        self.level
    }

    /// The names of the packs that it mounts.
    pub fn packs(&self) -> &[String] {
        self.packs.as_slice()
    }

    /// Whether a file may have `keep` there.
    pub fn keeps(&self) -> bool {
        self.keeps
    }

    /// The limits of a text, a file, a list and the like at this place.
    pub fn limits(&self) -> Limits {
        self.limits
    }

    /// The place with the limits of a text, a file, a list and the like of another.
    pub(crate) fn with_limits_of(mut self, other: &Self) -> Self {
        self.limits = other.limits;
        self
    }

    /// The hosts that it names, or nothing where it names none and every host is reached.
    pub(crate) fn hosts(&self) -> Option<&Hosts> {
        self.rare.as_ref()?.hosts.as_ref()
    }

    /// Holds an address to the form of one and to the `hosts` of the place, as an argument with
    /// the format `uri` is held to them where a place has them. A host that goes on to another
    /// address while it does an action, as by a redirect, asks this of each before it goes
    /// there. It gives the parts of the address, by which the request is then made.
    ///
    /// # Errors
    ///
    /// The failure that the action ends with: `bad_arguments` where it is no address, which
    /// begins with `http://` or `https://`, and `refused` where the place does not reach its
    /// host. Of the address the message has the host and nothing else.
    pub fn reaches<'a>(&self, address: &'a str) -> Fallible<Address<'a>> {
        let what = Spot::Named("url");
        crate::fits::as_address(address, self.hosts(), &what).map_err(|misfit| misfit.failure())
    }

    /// The place as one that keeps: a file may have `keep` there, and its host keeps
    /// the runs that wait. A host that is given where to keep says so of its place
    /// (RFC 0019, "State that stays").
    #[must_use]
    pub fn keeping(mut self) -> Self {
        self.keeps = true;
        self
    }

    /// The place with the pack of a source beside its own: the events and the
    /// actions of that pack are mounted, and of its facts those that are streams. A host of
    /// rules takes the pack of what gives it events so (RFC 0019, "The place").
    #[must_use]
    pub(crate) fn with_source(mut self, pack: &Pack) -> Self {
        // A place that lists the pack itself mounts it once.
        if !self.packs.has(&pack.name) {
            self.packs.names().push(pack.name.clone());
        }
        if let Some(only) = &mut self.only {
            only.names()
                .extend(pack.events.iter().map(|event| event.name.clone()));
            only.names()
                .extend(pack.actions.iter().map(|action| action.name.clone()));
        }
        // The other facts are left out by the pack, and not by their names: a name of
        // the place may fit a fact of the source, and a place may name none.
        self.takes_streams(pack);
        self.sources.push(pack.name.clone());
        self
    }

    /// Mounts the streams of a pack that a program or a source gives.
    fn takes_streams(&mut self, pack: &Pack) {
        if let Some(only) = &mut self.only {
            let streams = pack.facts.iter().filter(|fact| fact.stream);
            only.names().extend(streams.map(|fact| fact.name.clone()));
        }
    }

    /// The place without one of its packs, and why, for one who uses an action of it.
    #[must_use]
    pub(crate) fn without_pack(mut self, left: &Pack, why: &str) -> Self {
        self.packs.names().retain(|pack| *pack != left.name);
        let actions = left.actions.iter();
        self.rare
            .get_or_insert_default()
            .gave_way
            .extend(actions.map(|action| (action.name.clone(), why.to_owned())));
        self
    }

    /// The place with a pack whose program the host starts for a run, beside its own
    /// packs: the actions of that pack are mounted, of its facts those that are streams, and
    /// none of its events. Each of these is then of the run, since the program is, and a
    /// use of one has the effect `starts` before the words that the pack gives (RFC
    /// 0018, "Packs from a program").
    #[must_use]
    pub(crate) fn with_program(mut self, pack: &Pack) -> Self {
        // A place that lists the pack itself mounts it once.
        if !self.packs.has(&pack.name) {
            self.packs.names().push(pack.name.clone());
        }
        if let Some(only) = &mut self.only {
            only.names()
                .extend(pack.actions.iter().map(|action| action.name.clone()));
        }
        self.takes_streams(pack);
        let rare = self.rare.get_or_insert_default();
        rare.programs.push(pack.name.clone());
        self
    }

    /// Whether the actions of a pack are done by a program that the host starts.
    pub(crate) fn has_program(&self, pack: &str) -> bool {
        let rare = self.rare.as_ref();
        rare.is_some_and(|rare| rare.programs.iter().any(|of| of == pack))
    }

    /// Whether the host does not do the actions of a pack itself: it asks a program or the
    /// source of its events for them.
    pub(crate) fn asks_for(&self, pack: &str) -> bool {
        self.has_program(pack) || self.sources.iter().any(|source| source == pack)
    }

    /// Whether a fact of one of its packs is mounted here: by its name, and of a pack that
    /// is a source or that comes from a program none that is no stream: a value never waits.
    pub(crate) fn mounts_fact(&self, pack: &str, name: &str, is_stream: bool) -> bool {
        self.mounts(name) && (is_stream || !self.asks_for(pack))
    }

    /// Whether an event of one of its packs is mounted here: by its name, and none of
    /// a pack that comes from a program.
    pub(crate) fn mounts_event(&self, pack: &str, name: &str) -> bool {
        !self.has_program(pack) && self.mounts(name)
    }

    /// Whether a name of one of its packs is mounted here.
    pub fn mounts(&self, name: &str) -> bool {
        let Some(only) = &self.only else { return true };
        only.iter().any(|pattern| fits(pattern, name))
    }
}

/// The `hosts` of a place, which few have.
fn hosts_of(place: &Node<'_, '_>) -> Read<Option<Box<Rare>>> {
    let Some(written) = place.get("hosts") else {
        return Ok(None);
    };
    let name = place.need("place")?.text()?;
    match Hosts::read(name, place.texts("hosts")?) {
        Ok(hosts) => Ok(Some(Box::new(Rare {
            hosts: Some(hosts),
            ..Rare::default()
        }))),
        Err(at) => written.list()?[at].fail(
            "a host is a name or an IP address, with a port where it is not the one of `http` or `https`: `api.example.com`, `127.0.0.1:8080`, `localhost:*`, `*.example.com`",
        ),
    }
}

/// Whether a name of `only` fits a name of a pack: the name itself, or a beginning
/// of it with `*` after it.
pub(crate) fn fits(pattern: &str, name: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(beginning) => name.starts_with(beginning),
        None => pattern == name,
    }
}

/// A value of the data, with the way to it: the node that it was reached from, and
/// the step from there. The path is written out where something is wrong, and nowhere
/// else: a pack that is read is nearly always right.
struct Node<'a, 'p> {
    value: &'a Json,
    from: Option<(&'p Node<'a, 'p>, Step<'p>)>,
}

/// A step from a value to one inside it.
#[derive(Clone, Copy)]
enum Step<'p> {
    /// To the member of an object.
    Member(&'p str),
    /// To the entry of a list.
    Entry(usize),
}

impl<'a, 'p> Node<'a, 'p> {
    /// The path from the top of the data to this value, as `actions[2].params`.
    fn path(&self) -> String {
        let mut steps = Vec::new();
        let mut node = self;
        while let Some((above, step)) = node.from {
            steps.push(step);
            node = above;
        }
        let mut path = String::new();
        for step in steps.iter().rev() {
            match step {
                Step::Member(name) => {
                    if !path.is_empty() {
                        path.push('.');
                    }
                    path.push_str(name);
                }
                Step::Entry(at) => {
                    let _ = write!(path, "[{at}]");
                }
            }
        }
        path
    }

    fn fail<T>(&self, message: impl Into<String>) -> Read<T> {
        Err(DataError {
            at: self.path(),
            message: message.into(),
        })
    }

    fn expected<T>(&self, what: &str) -> Read<T> {
        self.fail(format!(
            "{what} was expected, and this is {}",
            self.value.kind()
        ))
    }

    fn object(&self) -> Read<()> {
        if matches!(self.value, Json::Object(_)) {
            Ok(())
        } else {
            self.expected("an object")
        }
    }

    /// The members of an object, each with its name and as a node that was reached
    /// from this one. What is no object has none.
    fn members<'s>(&'s self) -> impl Iterator<Item = (&'a str, Node<'a, 's>)> {
        let fields: &[(String, Json)] = match self.value {
            Json::Object(fields) => fields,
            _ => &[],
        };
        fields.iter().map(move |(name, value)| {
            let member = Node {
                value,
                from: Some((self, Step::Member(name))),
            };
            (name.as_str(), member)
        })
    }

    fn get<'s>(&'s self, name: &'s str) -> Option<Node<'a, 's>> {
        let value = self.value.get(name)?;
        Some(Node {
            value,
            from: Some((self, Step::Member(name))),
        })
    }

    fn need<'s>(&'s self, name: &'s str) -> Read<Node<'a, 's>> {
        match self.get(name) {
            Some(node) => Ok(node),
            None => self.fail(format!("`{name}` is missing")),
        }
    }

    fn list(&self) -> Read<Vec<Node<'a, '_>>> {
        let Json::List(values) = self.value else {
            return self.expected("an array");
        };
        Ok(values
            .iter()
            .enumerate()
            .map(|(at, value)| Node {
                value,
                from: Some((self, Step::Entry(at))),
            })
            .collect())
    }

    /// The entries of a list of objects, each read, with no name twice.
    fn each<T>(&self, name: &str, read: impl Fn(&Node<'a, '_>) -> Read<T>) -> Read<Vec<T>> {
        let Some(list) = self.get(name) else {
            return Ok(Vec::new());
        };
        let mut all = Vec::new();
        // In a table: a host may make a pack of thousands of entries, and each name
        // is held against those before it.
        let mut names: HashSet<&str> = HashSet::default();
        for entry in list.list()? {
            entry.object()?;
            if let Some(Json::Text(name)) = entry.value.get("name")
                && !names.insert(name)
            {
                return entry.fail(format!(
                    "the name `{name}` stands twice in `{}`",
                    list.path()
                ));
            }
            all.push(read(&entry)?);
        }
        Ok(all)
    }

    fn text(&self) -> Read<&'a str> {
        match self.value {
            Json::Text(text) => Ok(text),
            _ => self.expected("a string"),
        }
    }

    fn texts(&self, name: &str) -> Read<Vec<String>> {
        let Some(list) = self.get(name) else {
            return Ok(Vec::new());
        };
        list.list()?
            .iter()
            .map(|text| Ok(text.text()?.to_owned()))
            .collect()
    }

    fn description(&self) -> Read<Words> {
        self.get("description")
            .map_or(Ok(Words::default()), |description| {
                Ok(description.text()?.to_owned().into())
            })
    }

    fn bool(&self) -> Read<bool> {
        match self.value {
            Json::Bool(value) => Ok(*value),
            _ => self.expected("`true` or `false`"),
        }
    }

    fn number(&self) -> Read<f64> {
        match self.value {
            Json::Int(value) => Ok(*value as f64),
            Json::Num(value) => Ok(*value),
            _ => self.expected("a number"),
        }
    }

    /// A whole number that is not below 0.
    fn count(&self) -> Read<u64> {
        match self.value {
            Json::Int(value) if *value >= 0 => Ok(*value as u64),
            _ => self.fail("a whole number, 0 or more, was expected"),
        }
    }

    fn kind(&self) -> Read<Kinds> {
        let name = self.text()?;
        match Kinds::named(name) {
            Some(kinds) => Ok(kinds),
            None => self.fail(format!(
                "`{name}` is no type of JSON Schema: null, boolean, integer, number, string, array, object"
            )),
        }
    }

    /// One word of the language's shape: the name of a pack, of a place or of an answer.
    fn word(&self) -> Read<&'a str> {
        let text = self.text()?;
        if !is_word(text) {
            return self.fail(format!(
                "`{text}` is no word: a letter or `_`, then letters, digits and `_`"
            ));
        }
        if NEVER.contains(&text) {
            return self.fail(format!(
                "`{text}` is a word of the language, and cannot be a name"
            ));
        }
        Ok(text)
    }

    /// The name of a fact: a name, or that of a family, which has `*` as its last word.
    fn fact_name(&self) -> Read<&'a str> {
        let text = self.text()?;
        let Some(beginning) = text.strip_suffix(".*") else {
            return self.name(false);
        };
        if !beginning.split('.').all(is_word) {
            return self.fail(format!(
                "`{text}` is no name of a family: words of letters, digits and `_`, with dots between them, and `.*` after them"
            ));
        }
        let first = beginning.split('.').next().unwrap_or("");
        if NEVER.contains(&first) {
            return self.fail(format!(
                "`{first}` is a word of the language, and cannot begin a name"
            ));
        }
        Ok(text)
    }

    /// A name with dots: that of a fact, an action or an event. One that a file could
    /// never write is refused here, where the host's author sees it.
    fn name(&self, action: bool) -> Read<&'a str> {
        let text = self.text()?;
        let mut words = text.split('.');
        let first = words.next().unwrap_or("");
        if !is_word(first) || !words.clone().all(is_word) {
            return self.fail(format!(
                "`{text}` is no name: words of letters, digits and `_`, with dots between them"
            ));
        }
        if NEVER.contains(&first) {
            return self.fail(format!(
                "`{first}` is a word of the language, and cannot begin a name"
            ));
        }
        let begins_step = [
            "let", "set", "if", "for", "while", "wait", "defer", "return", "stop", "break",
            "continue", "fail", "retry",
        ];
        if action && words.next().is_none() && begins_step.contains(&first) {
            return self.fail(format!(
                "a step that begins with `{first}` is the language's, so no step could use an action of that name"
            ));
        }
        Ok(text)
    }

    /// A name of `only`: a name, or a beginning with `*` after it.
    fn pattern(&self) -> Read<String> {
        let text = self.text()?;
        let name = text.strip_suffix('*').unwrap_or(text);
        let name = name.strip_suffix('.').unwrap_or(name);
        if name.split('.').all(is_word) || (name.is_empty() && text == "*") {
            Ok(text.to_owned())
        } else {
            self.fail(format!(
                "`{text}` is no name, and no beginning of names with `*` after it, as `pane.*`"
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pack of RFC 0017, "Packs".
    const GUARD: &str = r#"{
      "pack": "guard",
      "version": 1,
      "facts": [
        {"name": "branch", "type": {"type": "string"}, "description": "The branch of the folder the agent works in."}
      ],
      "actions": [
        {"name": "log.add", "description": "Adds a line to the log.", "main": "text", "effect": ["writes"],
         "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}
      ],
      "events": [
        {"name": "tool.use", "description": "An agent is about to use a tool.", "within": 0.05,
         "fields": {"type": "object", "properties": {"tool": {"type": "string"}, "command": {"type": "string"}}},
         "answers": [
           {"name": "deny", "main": "text",
            "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}},
           {"name": "allow"}
         ],
         "combine": ["deny", "allow"]}
      ]
    }"#;

    fn pack_error(text: &str) -> String {
        Pack::from_json(text).expect_err(text).to_string()
    }

    #[test]
    fn the_pack_of_the_rfc_is_read() {
        let pack = Pack::from_json(GUARD).unwrap();
        assert_eq!((pack.name(), pack.version()), ("guard", 1));
        assert_eq!(pack.facts[0].name, "branch");
        assert_eq!(pack.facts[0].kind.kinds, Kinds::STRING);
        assert!(!pack.facts[0].stream);
        let action = &pack.actions[0];
        assert_eq!(
            (action.name.as_str(), action.main.as_deref()),
            ("log.add", Some("text"))
        );
        assert_eq!(action.effect.every, ["writes"]);
        assert_eq!(action.params.required, ["text"]);
        assert!(action.params.closed);
        assert!(
            action
                .params
                .property("text")
                .is_some_and(|text| text.kinds == Kinds::STRING)
        );
        assert!(!action.gives.fits_nothing());
        let event = &pack.events[0];
        assert_eq!(event.within, Some(0.05));
        assert_eq!(event.answers.len(), 2);
        assert!(event.answers[1].params.properties.is_empty() && event.answers[1].params.closed);
        assert_eq!(
            event.combine,
            Combine::Order(vec!["deny".to_owned(), "allow".to_owned()])
        );
    }

    #[test]
    fn an_event_gathers_in_a_list_of_its_own() {
        let pack =
            |event: &str| format!(r#"{{"pack": "p", "events": [{{"name": "e", {event}}}]}}"#);
        let fields = r#""fields": {"type": "object", "properties": {
            "at": {"type": "array"}, "as": {"type": "string"}, "or": {"type": ["array", "null"]}}}"#;
        let read = Pack::from_json(&pack(&format!(r#""gathers": "at", {fields}"#))).unwrap();
        assert_eq!(read.events[0].gathers(), Some("at"));
        let read = Pack::from_json(&pack(fields)).unwrap();
        assert_eq!(read.events[0].gathers(), None);
        let no_list =
            "events[0].gathers: `gathers` is the name of a field of the event that is a list";
        for wrong in [
            r#""gathers": "as""#,
            r#""gathers": "or""#,
            r#""gathers": "none""#,
        ] {
            assert_eq!(
                pack_error(&pack(&format!("{wrong}, {fields}"))),
                no_list,
                "{wrong}"
            );
        }
        // An event that does not say its fields has no list by a name either.
        assert_eq!(pack_error(&pack(r#""gathers": "at""#)), no_list);
        let error = pack_error(&pack(r#""gathers": 1"#));
        assert!(
            error.starts_with("events[0].gathers: a string was expected"),
            "{error}"
        );
        let asks = format!(r#""gathers": "at", "answers": [{{"name": "yes"}}], {fields}"#);
        let error = pack_error(&pack(&asks));
        assert!(
            error.contains("an event that takes answers does not gather"),
            "{error}"
        );
    }

    /// A parameter has an effect of its own, and a schema further inside it has none.
    #[test]
    fn a_use_has_the_effects_of_what_it_gives() {
        let pack = Pack::from_json(
            r#"{"pack": "p",
                "facts": [{"name": "f", "params": {"type": "object", "properties": {
                    "a": {"type": "string"}, "b": {"type": "string", "effect": ["reads"]}}}}],
                "actions": [
                    {"name": "a", "effect": ["starts"], "params": {"type": "object", "properties": {
                        "one": {"effect": ["writes", "starts"]},
                        "two": {"type": "object", "properties": {"in": {"type": "string", "effect": ["prints"]}}},
                        "three": {"effect": ["reads", "writes"]},
                        "four": true}}},
                    {"name": "b"}]}"#,
        )
        .unwrap();
        let of = |given: &[&str]| {
            let action = &pack.actions[0];
            let given = given.iter().copied();
            action.effect.of_use(Some(&action.params), given).join(" ")
        };
        assert_eq!(of(&[]), "starts");
        assert_eq!(of(&["two", "four", "in", "none"]), "starts");
        assert_eq!(of(&["one"]), "starts writes");
        // In the order of the parameters, whatever that of the use.
        assert_eq!(of(&["three", "one"]), "starts writes reads");
        assert_eq!(of(&["three"]), "starts reads writes");
        let fact = &pack.facts[0];
        let of = |given: &str| {
            fact.effect
                .of_use(fact.params.as_ref(), [given].into_iter())
        };
        assert_eq!((of("a").len(), of("b")), (0, vec!["reads".to_owned()]));
        assert_eq!(pack.actions[1].effect, Effects::default());
        for (effect, wrong) in [
            (r#""writes""#, "an array was expected, and this is a string"),
            ("[1]", "a string was expected, and this is a number"),
        ] {
            let text = format!(
                r#"{{"pack": "p", "actions": [{{"name": "a", "params": {{"type": "object",
                    "properties": {{"to": {{"type": "string", "effect": {effect}}}}}}}}}]}}"#
            );
            let error = Pack::from_json(&text).unwrap_err().to_string();
            let at = "actions[0].params.properties.to.effect";
            assert!(error.starts_with(at) && error.ends_with(wrong), "{error}");
        }
    }

    #[test]
    fn a_schema_that_names_its_values_and_no_type_has_their_types() {
        let pack = Pack::from_json(
            r#"{"pack": "p", "facts": [
                {"name": "os", "type": {"enum": ["linux", "macos"]}},
                {"name": "mixed", "type": {"enum": ["a", 1, 2.5, null]}},
                {"name": "one", "type": {"const": true}},
                {"name": "typed", "type": {"type": ["string", "null"], "enum": ["a"]}},
                {"name": "either", "type": {"anyOf": [{"type": "integer"}], "enum": ["a"]}},
                {"name": "nothing", "type": {"enum": []}}]}"#,
        )
        .unwrap();
        let kinds = |name: &str| {
            let fact = pack.facts.iter().find(|fact| &*fact.name == name).unwrap();
            fact.kind.kinds
        };
        assert_eq!(kinds("os"), Kinds::STRING);
        assert_eq!(
            kinds("mixed"),
            Kinds::STRING
                .with(Kinds::INTEGER)
                .with(Kinds::FRACTION)
                .with(Kinds::NULL)
        );
        assert_eq!(kinds("one"), Kinds::BOOLEAN);
        // A type that is written stands, and so do the types of alternatives.
        assert_eq!(kinds("typed"), Kinds::STRING.with(Kinds::NULL));
        assert_eq!(kinds("either"), Kinds::INTEGER);
        assert_eq!(kinds("nothing"), Kinds::NONE);
    }

    #[test]
    fn a_member_of_a_schema_is_found_by_its_name_among_few_and_among_many() {
        // A schema of many members keeps them in the order of their names too. Each is
        // found, in a schema of few and of many, one that is none is not, and a
        // member that is needed is one of them wherever it stands.
        for count in [1usize, FEW, FEW + 1, 400] {
            let members: Vec<String> = (0..count)
                .map(|at| format!(r#""m{at}": {{"type": "integer", "description": "{at}"}}"#))
                .collect();
            let text = format!(
                r#"{{"pack": "p", "actions": [{{"name": "a", "params": {{"type": "object",
                    "properties": {{{}}}, "required": ["m0", "m{}"]}}}}]}}"#,
                members.join(", "),
                count - 1
            );
            let pack = Pack::from_json(&text).unwrap();
            let params = &pack.actions[0].params;
            let names: Vec<String> = (0..count).map(|at| format!("m{at}")).collect();
            assert_eq!(params.properties().collect::<Vec<_>>(), names, "{count}");
            for (at, name) in names.iter().enumerate() {
                let member = params.property(name).unwrap();
                assert_eq!(
                    member.description.as_deref(),
                    Some(&*at.to_string()),
                    "{count}"
                );
            }
            for none in ["m", "m400", "M0", ""] {
                assert!(params.property(none).is_none(), "{count} {none}");
            }
            // A member that is needed and is none of them is told, among many too.
            let wrong = text.replace(r#""required": ["m0""#, r#""required": ["m""#);
            let error = Pack::from_json(&wrong).unwrap_err();
            assert_eq!(
                error.to_string(),
                "actions[0].params.required[0]: `m` is required and is none of the `properties`",
                "{count}"
            );
        }
    }

    #[test]
    fn a_schema_is_read_as_far_as_the_checker_reads_it() {
        let pack = Pack::from_json(
            r#"{"pack": "p", "actions": [
                {"name": "script.fail", "gives": false, "params": {"type": "object", "properties": {
                    "message": {"type": ["string", "null"], "description": "What to say."},
                    "status": {"type": "integer", "minimum": 1},
                    "how": {"enum": ["soft", "hard"]},
                    "words": {"type": "array", "items": {"type": "string"}},
                    "either": {"anyOf": [{"type": "number"}, {"type": "boolean"}]}},
                    "additionalProperties": true}}]}"#,
        )
        .unwrap();
        let action = &pack.actions[0];
        assert!(action.gives.fits_nothing());
        assert!(!action.params.closed);
        let property = |name| action.params.property(name).unwrap();
        assert!(
            property("message").kinds.has(Kinds::NULL)
                && property("message").kinds.has(Kinds::STRING)
        );
        assert_eq!(
            property("message").description.as_deref(),
            Some("What to say.")
        );
        assert_eq!(property("status").kinds, Kinds::INTEGER);
        assert_eq!(
            property("how").one_of.as_ref().map(|all| all.len()),
            Some(2)
        );
        assert_eq!(
            property("words").items.as_ref().map(|items| items.kinds),
            Some(Kinds::STRING)
        );
        assert!(
            property("either").kinds.has(Kinds::INTEGER)
                && property("either").kinds.has(Kinds::BOOLEAN)
        );
        assert!(!property("either").kinds.has(Kinds::STRING));
    }

    #[test]
    fn what_is_wrong_in_a_pack_is_told_with_its_path() {
        assert_eq!(
            pack_error("[]"),
            "an object was expected, and this is an array"
        );
        assert_eq!(pack_error("{}"), "`pack` is missing");
        for (program, says) in [
            (r#""db""#, "program: "),
            (
                "[]",
                "program: `program` is a command, and names a program first",
            ),
            ("[1]", "program[0]: "),
            (
                r#"["", "a"]"#,
                "program[0]: the first text of `program` names a program, and is empty",
            ),
            (
                r#"["a", "b\u0000"]"#,
                "program[1]: a word of a command holds no byte of zero",
            ),
        ] {
            let error = pack_error(&format!(r#"{{"pack": "p", "program": {program}}}"#));
            assert!(error.starts_with(says), "{program}: {error}");
        }
        assert_eq!(
            pack_error(r#"{"pack": "a b"}"#),
            "pack: `a b` is no word: a letter or `_`, then letters, digits and `_`"
        );
        assert_eq!(
            pack_error(r#"{"pack": "p", "facts": [{"name": "in"}]}"#),
            "facts[0].name: `in` is a word of the language, and cannot begin a name"
        );
        assert_eq!(
            pack_error(r#"{"pack": "p", "actions": [{"name": "wait"}]}"#),
            "actions[0].name: a step that begins with `wait` is the language's, so no step could use an action of that name"
        );
        assert!(
            Pack::from_json(
                r#"{"pack": "p", "actions": [{"name": "wait.long"}], "facts": [{"name": "wait"}]}"#
            )
            .is_ok()
        );
        assert_eq!(
            pack_error(r#"{"pack": "p", "actions": [{"name": "a"}, {"name": "a"}]}"#),
            "actions[1]: the name `a` stands twice in `actions`"
        );
        assert_eq!(
            pack_error(r#"{"pack": "p", "actions": [{"name": "a", "main": "text"}]}"#),
            "actions[0].main: `text` is none of the `properties` of `params`"
        );
        assert_eq!(
            pack_error(
                r#"{"pack": "p", "actions": [{"name": "a", "params": {"type": "string"}}]}"#
            ),
            "actions[0].params: a JSON Schema of an object was expected: {\"type\": \"object\", \"properties\": {…}}"
        );
        assert_eq!(
            pack_error(r#"{"pack": "p", "facts": [{"name": "a", "type": {"type": "text"}}]}"#),
            "facts[0].type.type: `text` is no type of JSON Schema: null, boolean, integer, number, string, array, object"
        );
        assert_eq!(
            pack_error(
                r#"{"pack": "p", "events": [{"name": "e", "answers": [{"name": "deny"}], "combine": ["allow"]}]}"#
            ),
            "events[0].combine[0]: `allow` is no answer of this event"
        );
        assert_eq!(
            pack_error(
                r#"{"pack": "p", "events": [{"name": "e", "answers": [{"name": "reply",
                    "params": {"type": "object", "properties": {"answer": {"type": "string"}}}}]}]}"#
            ),
            "events[0].answers[0]: no parameter of an answer is named `answer`: an answer is a record with its name in that field"
        );
        assert!(pack_error(r#"{"pack": "p",}"#).contains("at byte 13"));
    }

    #[test]
    fn a_family_of_facts_is_named_with_a_star_as_its_last_word() {
        let pack = Pack::from_json(
            r#"{"pack": "p", "facts": [
                {"name": "var.*", "type": {"type": "string"}},
                {"name": "front.var.*"},
                {"name": "var"},
                {"name": "front.folder"}],
              "actions": [{"name": "var.set"}]}"#,
        )
        .unwrap();
        let families: Vec<Option<&str>> = pack.facts.iter().map(Fact::family).collect();
        assert_eq!(families, [Some("var"), Some("front.var"), None, None]);
        // The star stands for one word, the last, and after words.
        for name in ["*", ".*", "var.*.x", "var.**", "var*", "a b.*", "var..*"] {
            let text = format!(r#"{{"pack": "p", "facts": [{{"name": "{name}"}}]}}"#);
            let error = pack_error(&text);
            assert!(
                error.starts_with(&format!("facts[0].name: `{name}` is no name")),
                "{error}"
            );
        }
        assert_eq!(
            pack_error(r#"{"pack": "p", "facts": [{"name": "a b.*"}]}"#),
            "facts[0].name: `a b.*` is no name of a family: words of letters, digits and `_`, with dots between them, and `.*` after them"
        );
        assert_eq!(
            pack_error(r#"{"pack": "p", "facts": [{"name": "in.*"}]}"#),
            "facts[0].name: `in` is a word of the language, and cannot begin a name"
        );
        // A word that begins functions of the language begins a fact and a family as any
        // other does: so the language may gain a first word, and no pack is refused.
        for name in ["path.*", "json.*", "shell.sep"] {
            let text = format!(r#"{{"pack": "p", "facts": [{{"name": "{name}"}}]}}"#);
            assert!(Pack::from_json(&text).is_ok(), "{name}");
        }
        assert!(Pack::from_json(r#"{"pack": "p", "facts": [{"name": "a.path.*"}]}"#).is_ok());
        // Only a fact is a family.
        for list in ["actions", "events"] {
            let text = format!(r#"{{"pack": "p", "{list}": [{{"name": "var.*"}}]}}"#);
            assert_eq!(
                pack_error(&text),
                format!(
                    "{list}[0].name: `var.*` is no name: words of letters, digits and `_`, with dots between them"
                )
            );
        }
        // A family has each of its names, so no other fact of the pack has one, on
        // whichever side of it that fact stands.
        assert_eq!(
            pack_error(
                r#"{"pack": "p", "facts": [{"name": "var.*"}, {"name": "x"}, {"name": "var.file"}]}"#
            ),
            "facts[2]: `var.file` is a name of the family `var.*`, which stands in `facts` as well"
        );
        assert_eq!(
            pack_error(r#"{"pack": "p", "facts": [{"name": "a.var.file"}, {"name": "a.var.*"}]}"#),
            "facts[0]: `a.var.file` is a name of the family `a.var.*`, which stands in `facts` as well"
        );
        assert_eq!(
            pack_error(r#"{"pack": "p", "facts": [{"name": "var.*"}, {"name": "var.*"}]}"#),
            "facts[1]: the name `var.*` stands twice in `facts`"
        );
        // A name with more words than the family has is none of its names.
        assert!(
            Pack::from_json(
                r#"{"pack": "p", "facts": [{"name": "var.*"}, {"name": "var.a.b"}, {"name": "var.b.*"}]}"#
            )
            .is_ok()
        );
    }

    #[test]
    fn a_place_is_read() {
        let place = Place::from_json(
            r#"{"place": "guard", "level": 1, "packs": ["guard"], "only": ["branch", "tool.*"], "units": 10000}"#,
        )
        .unwrap();
        assert_eq!((place.name(), place.level()), ("guard", 1));
        assert_eq!(place.packs(), ["guard"]);
        assert!(place.mounts("branch") && place.mounts("tool.use") && !place.mounts("log.add"));
        assert_eq!(
            (place.units, place.calls, place.parallel, place.keeps),
            (Some(10_000), None, 1, false)
        );
        assert_eq!(place.limits(), Limits::default());
        let run = Place::from_json(
            r#"{"place": "run", "level": 3, "packs": ["proc", "files"], "parallel": 64,
                "limits": {"text": 67108864, "list": 1000000}}"#,
        )
        .unwrap();
        assert!(run.mounts("anything"));
        assert_eq!((run.units, run.calls, run.parallel), (None, None, 64));
        assert_eq!(
            (run.limits().text, run.limits().list, run.limits().depth),
            (64 << 20, 1_000_000, 64)
        );
    }

    #[test]
    fn what_is_wrong_in_a_place_is_told() {
        let error = |text: &str| Place::from_json(text).expect_err(text).to_string();
        assert_eq!(
            error(r#"{"place": "p", "level": 4}"#),
            "level: `level` is 1, 2 or 3"
        );
        assert_eq!(
            error(r#"{"place": "p", "level": 1}"#),
            "a place of level 1 sets `units`: only a place of level 3 may leave it out"
        );
        assert_eq!(
            error(r#"{"place": "p", "level": 2, "units": 5}"#),
            "a place of level 2 sets `calls`: only a place of level 3 may leave it out"
        );
        assert_eq!(
            error(r#"{"place": "p", "level": 3, "parallel": 0}"#),
            "parallel: `parallel` is a whole number, 1 or more"
        );
        assert_eq!(
            error(r#"{"place": "p", "level": 3, "only": ["a b"]}"#),
            "only[0]: `a b` is no name, and no beginning of names with `*` after it, as `pane.*`"
        );
    }
}

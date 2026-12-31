//! What an error is about, beside its sentence: the parts that the sentence is made of,
//! for a host that says it in another language, and for one that must not show what the
//! data held (RFC 0017, "What an error is about").
//!
//! The parts are of the text of a file and of the schemas of its packs, never of the
//! data: whoever makes an [`About`] here gives it nothing that a run computed.

use std::fmt;
use std::sync::Arc;

use crate::functions::KindSet;
use crate::json::Json;
use crate::one_of::OneOf;
use crate::pack::Range;
use crate::value::{Kind, Value};

/// What does not fit, with `bad_arguments`: by this a host chooses its sentence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Why {
    /// A parameter or a field that is needed is not given.
    Missing,
    /// Nothing there has the name.
    Unknown,
    /// It is given a second time.
    Twice,
    /// The value is of another kind.
    Kind,
    /// The value is none of those that the schema names.
    OneOf,
    /// The value is outside the bounds.
    Range,
    /// The number of its elements is outside the bounds.
    Count,
}

impl Why {
    /// Every one of them.
    pub const ALL: &'static [Self] = &[
        Self::Missing,
        Self::Unknown,
        Self::Twice,
        Self::Kind,
        Self::OneOf,
        Self::Range,
        Self::Count,
    ];

    /// The word, as `--json` prints it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::Unknown => "unknown",
            Self::Twice => "twice",
            Self::Kind => "kind",
            Self::OneOf => "one_of",
            Self::Range => "range",
            Self::Count => "count",
        }
    }
}

/// The word, [`Why::as_str`].
impl fmt::Display for Why {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Who gave a failure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum By {
    /// The language: its specification says that the step fails.
    Language,
    /// The host, as its answer for a fact or an action.
    #[default]
    Host,
    /// The script, with a `fail`: the code, the message and the result may be computed
    /// from what the run was given.
    Script,
}

impl By {
    /// Every one of them.
    pub const ALL: &'static [Self] = &[Self::Language, Self::Host, Self::Script];

    /// The word, as `--json` prints it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Language => "language",
            Self::Host => "host",
            Self::Script => "script",
        }
    }
}

/// The word, [`By::as_str`].
impl fmt::Display for By {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A step on the way from what an error names to the value that it is about.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Step {
    /// The field with this name.
    Field(String),
    /// An element of a list.
    Element,
}

/// The parts of an error, each where it is known.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    why: Option<Why>,
    name: Option<String>,
    within: Option<String>,
    path: Vec<Step>,
    takes: Option<KindSet>,
    given: Option<KindSet>,
    one_of: Option<Arc<[Json]>>,
    least: Option<Json>,
    most: Option<Json>,
    lacks: Vec<String>,
    /// Whether what it lacks are parts among steps, each with a block.
    among_steps: bool,
}

/// No number of JSON is another than itself.
impl Eq for About {}

impl About {
    /// What does not fit, with `bad_arguments`.
    pub const fn why(&self) -> Option<Why> {
        self.why
    }

    /// The name that the error is about: of a parameter, a field, a fact, an action, a
    /// function, an event, or a limit of the place.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The name of what has it, as the action of a parameter. `--json` calls it `in`.
    pub fn within(&self) -> Option<&str> {
        self.within.as_deref()
    }

    /// The way from the name to the value, where that lies further in.
    pub fn path(&self) -> &[Step] {
        &self.path
    }

    /// The kinds of value that are taken there.
    pub const fn takes(&self) -> Option<KindSet> {
        self.takes
    }

    /// The kinds that the value given may have: one, while a file runs.
    pub const fn given(&self) -> Option<KindSet> {
        self.given
    }

    /// The values that the schema names, where the value is to be one of them.
    pub fn one_of(&self) -> Vec<Value> {
        let all = self.one_of.iter().flat_map(|all| all.iter());
        all.filter_map(value).collect()
    }

    /// The least that is taken there: a number, or for a duration its seconds.
    pub fn least(&self) -> Option<Value> {
        self.least.as_ref().and_then(value)
    }

    /// The most that is taken there, as [`About::least`].
    pub fn most(&self) -> Option<Value> {
        self.most.as_ref().and_then(value)
    }

    /// What has no part in a `match`, with `missing_case`: the names of records and the
    /// values, each as a part begins with it. There are none where that may be anything.
    pub fn lacks(&self) -> &[String] {
        &self.lacks
    }

    /// Whether each part that is missing has a block of steps, and no value.
    pub(crate) const fn is_among_steps(&self) -> bool {
        self.among_steps
    }
}

/// A value that a schema writes.
pub(crate) fn value(json: &Json) -> Option<Value> {
    let mut free = crate::failure::Work::new(None, crate::pack::Limits::default());
    Value::of_json(json, &mut free).ok()
}

/// What takes a value, as a message names it: `` an element of `panes` of `layout` ``.
/// It is put together where a value goes in, and written out only where one does not fit.
#[derive(Clone, Copy)]
pub(crate) enum Spot<'a> {
    /// An action, a function or a fact, by its name.
    Named(&'a str),
    /// Another thing, by its words and by the name in them.
    Said { words: &'a str, name: &'a str },
    /// A parameter or a field of it, by its name.
    Of(&'a str, &'a Spot<'a>),
    /// An element of a list.
    Element(&'a Spot<'a>),
}

impl fmt::Display for Spot<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Named(name) => write!(f, "`{name}`"),
            Self::Said { words, .. } => f.write_str(words),
            Self::Of(name, of) => write!(f, "`{name}` of {of}"),
            Self::Element(of) => write!(f, "an element of {of}"),
        }
    }
}

impl<'a> Spot<'a> {
    /// The name of what is at the bottom of it.
    pub(crate) const fn root(&self) -> &'a str {
        let mut at = *self;
        loop {
            match at {
                Self::Named(name) | Self::Said { name, .. } => return name,
                Self::Of(_, of) | Self::Element(of) => at = *of,
            }
        }
    }

    /// The parts of an error that stands here: the name of the parameter and what has it,
    /// and the way from there. Where the thing itself takes the value, the name is its own.
    pub(crate) fn about(&self) -> About {
        let (mut path, mut at) = (Vec::new(), *self);
        while let Self::Of(_, of) | Self::Element(of) = at {
            path.push(match at {
                Self::Of(name, _) => Step::Field(name.to_owned()),
                _ => Step::Element,
            });
            at = *of;
        }
        path.reverse();
        let root = self.root().to_owned();
        match path.first() {
            Some(Step::Field(_)) => {
                let Step::Field(name) = path.remove(0) else {
                    return About::default();
                };
                About::of(Some(name), Some(root), path)
            }
            _ => About::of(Some(root), None, path),
        }
    }

    /// The parts of an error that stands here, where something is not given, not known or
    /// given twice.
    pub(crate) fn is(&self, why: Why) -> About {
        About {
            why: Some(why),
            ..self.about()
        }
    }

    /// A name that nothing here has, which only the data has: it is in no part, and the
    /// parts say what has not got it.
    pub(crate) fn lacks_what_is_given(&self) -> About {
        let About {
            name, within, path, ..
        } = self.about();
        match within {
            // An action that was handed a parameter that it has not.
            None => About {
                why: Some(Why::Unknown),
                within: name,
                path,
                ..About::default()
            },
            within => About {
                why: Some(Why::Unknown),
                ..About::of(name, within, path)
            },
        }
    }

    /// A value of another kind.
    pub(crate) fn takes(&self, takes: KindSet, given: KindSet) -> About {
        About {
            takes: Some(takes),
            given: Some(given),
            ..self.is(Why::Kind)
        }
    }

    /// A value that is none of those of the schema.
    pub(crate) fn one_of(&self, values: &OneOf) -> About {
        About {
            one_of: Some(values.all()),
            ..self.is(Why::OneOf)
        }
    }

    /// A value outside the bounds of the schema.
    pub(crate) fn range(&self, range: &Range, given: Kind) -> About {
        let [least, most] = range.ends().map(|end| end.cloned());
        About {
            given: Some(KindSet::one(given)),
            least,
            most,
            ..self.is(Why::Range)
        }
    }

    /// An int below the least that a function takes.
    pub(crate) fn at_least(&self, least: i64) -> About {
        About {
            given: Some(KindSet::one(Kind::Int)),
            least: Some(Json::Int(least)),
            ..self.is(Why::Range)
        }
    }

    /// A list with too few elements or too many.
    pub(crate) fn count(&self, range: &Range) -> About {
        let [least, most] = range.ends().map(|end| end.cloned());
        About {
            least,
            most,
            ..self.is(Why::Count)
        }
    }
}

impl About {
    fn of(name: Option<String>, within: Option<String>, path: Vec<Step>) -> Self {
        Self {
            name,
            within,
            path,
            ..Self::default()
        }
    }

    /// The same of a part of the value that it is about.
    pub(crate) fn further(mut self, step: Step) -> Self {
        match (step, &self.within) {
            (Step::Field(name), None) if self.path.is_empty() => {
                self.within = self.name.replace(name);
            }
            (step, _) => self.path.push(step),
        }
        self
    }

    /// The same, with why the value does not fit.
    pub(crate) fn is(self, why: Why) -> Self {
        Self {
            why: Some(why),
            ..self
        }
    }

    /// The same with the values of which it is none.
    pub(crate) fn of_one(self, values: &OneOf) -> Self {
        Self {
            one_of: Some(values.all()),
            ..self.is(Why::OneOf)
        }
    }

    /// The same, where the kinds are known of the value alone.
    pub(crate) const fn with_given(mut self, given: KindSet) -> Self {
        self.given = Some(given);
        self
    }

    /// An error about a name.
    pub(crate) fn named(name: &str) -> Self {
        Self::of(Some(name.to_owned()), None, Vec::new())
    }

    /// An error about a name of something.
    pub(crate) fn named_in(name: &str, within: &str) -> Self {
        Self::of(Some(name.to_owned()), Some(within.to_owned()), Vec::new())
    }

    /// An error about how something is used, of which no one parameter is the matter.
    pub(crate) fn within_alone(within: &str) -> Self {
        Self::of(None, Some(within.to_owned()), Vec::new())
    }

    /// A value of a kind that is not taken where it stands.
    pub(crate) fn kinds(takes: KindSet, given: KindSet) -> Self {
        Self {
            takes: Some(takes),
            given: Some(given),
            ..Self::default()
        }
    }

    /// The same with the kinds that are taken, and the kind of the value that was given.
    pub(crate) fn of_kinds(self, takes: KindSet, given: KindSet) -> Self {
        Self {
            takes: Some(takes),
            given: Some(given),
            ..self
        }
    }

    /// A value alone of a kind that is not taken where it stands, where the sentence
    /// alone says what is.
    pub(crate) fn given_alone(given: KindSet) -> Self {
        Self {
            given: Some(given),
            ..Self::default()
        }
    }

    /// A limit of the place, by the name that the place gives it.
    pub(crate) fn limit(name: &str, most: u64) -> Self {
        Self {
            most: Some(Json::Int(i64::try_from(most).unwrap_or(i64::MAX))),
            ..Self::named(name)
        }
    }

    /// What has no part in a `match`.
    pub(crate) fn lacking(lacks: Vec<String>, among_steps: bool) -> Self {
        Self {
            lacks,
            among_steps,
            ..Self::default()
        }
    }

    /// The parts as a record, for a host that hands them on as a value.
    pub fn to_value(&self) -> Value {
        value(&self.as_json()).unwrap_or(Value::None)
    }

    /// The parts as an object of JSON, on one line, those alone that are known.
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        self.as_json().write(&mut out);
        out
    }

    fn as_json(&self) -> Json {
        let text = |text: &str| Json::Text(text.to_owned());
        let kinds =
            |kinds: KindSet| Json::List(kinds.kinds().map(|kind| text(kind.as_str())).collect());
        let path = self.path.iter().map(|step| match step {
            Step::Field(name) => text(name),
            Step::Element => text("[]"),
        });
        let parts = [
            ("why", self.why.map(|why| text(why.as_str()))),
            ("name", self.name.as_deref().map(text)),
            ("in", self.within.as_deref().map(text)),
            (
                "path",
                (!self.path.is_empty()).then(|| Json::List(path.collect())),
            ),
            ("takes", self.takes.map(kinds)),
            ("given", self.given.map(kinds)),
            (
                "one_of",
                self.one_of
                    .as_ref()
                    .filter(|all| !all.is_empty())
                    .map(|all| Json::List(all.to_vec())),
            ),
            ("least", self.least.clone()),
            ("most", self.most.clone()),
            (
                "lacks",
                (!self.lacks.is_empty())
                    .then(|| Json::List(self.lacks.iter().map(|one| text(one)).collect())),
            ),
        ];
        let known = parts.into_iter();
        Json::Object(
            known
                .filter_map(|(name, part)| Some((name.to_owned(), part?)))
                .collect(),
        )
    }

    /// Reads the parts of a failure from what [`About::to_json`] wrote. What a `match` lacks is
    /// told before a run, so no failure has it.
    pub(crate) fn read(json: &str) -> Option<Self> {
        let Json::Object(parts) = Json::read(json).ok()? else {
            return None;
        };
        let text = |json: &Json| match json {
            Json::Text(text) => Some(text.clone()),
            _ => None,
        };
        let kinds = |json: &Json| {
            let Json::List(names) = json else { return None };
            names.iter().try_fold(KindSet::EMPTY, |all, name| {
                let mut every = Kind::ALL.into_iter();
                let kind = every.find(|kind| Json::Text(kind.as_str().to_owned()) == *name)?;
                Some(all.with(KindSet::one(kind)))
            })
        };
        let mut about = Self::default();
        for (name, part) in &parts {
            match name.as_str() {
                "why" => {
                    let word = text(part)?;
                    about.why = Some(*Why::ALL.iter().find(|why| why.as_str() == word)?);
                }
                "name" => about.name = Some(text(part)?),
                "in" => about.within = Some(text(part)?),
                "path" => {
                    let Json::List(steps) = part else { return None };
                    let step = |json: &Json| {
                        Some(match text(json)? {
                            element if element == "[]" => Step::Element,
                            name => Step::Field(name),
                        })
                    };
                    about.path = steps.iter().map(step).collect::<Option<_>>()?;
                }
                "takes" => about.takes = Some(kinds(part)?),
                "given" => about.given = Some(kinds(part)?),
                "one_of" => {
                    let Json::List(values) = part else {
                        return None;
                    };
                    about.one_of = Some(values.as_slice().into());
                }
                "least" => about.least = Some(part.clone()),
                "most" => about.most = Some(part.clone()),
                _ => return None,
            }
        }
        Some(about)
    }
}

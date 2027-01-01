//! A failure: what a value or a step gives when it cannot be computed or done (RFC 0017,
//! "The language: values" and "steps"), and the work that a value or a run may do before
//! it fails with `limit` ("The language: limits").

use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::about::{About, By};
use crate::functions::KindSet;
use crate::pack::Limits;
use crate::purse::{Purse, Reached, Spent};
use crate::span::Origin;
use crate::value::{Record, Text, Value};

/// The code of a failure.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum FailureCode {
    /// A field, a place or an element that was asked for is not there, or a part of
    /// `none` was asked for.
    NotThere,
    /// An operation or a function got a kind of value that it does not take.
    WrongKind,
    /// A function could not read its text.
    BadInput,
    /// A division by 0, an `int` past its range, or a `concurrent` or a `parallel`
    /// of less than 1.
    OutOfRange,
    /// The host refused this use.
    Refused,
    /// A limit was reached.
    Limit,
    /// What was given to an action does not fit what it takes.
    BadArguments,
    /// A `fail` with a text.
    Failed,
    /// A `wait until` ended at its limit.
    Timeout,
    /// A code of a host, or of a `fail` with a record: a word in lower case.
    Other(Arc<str>),
}

/// The failure of an operation or a function that was given a kind of value that it
/// does not take. Where one of the values that it was given is `none`, the failure is
/// that the value is not there, which `??` takes: a field that is absent and one that
/// is `none` are taken alike (RFC 0017, "The language: values").
#[cold]
pub(crate) fn wrong_kind(given: &[&Value], message: String) -> Box<Failure> {
    let code = if given.iter().any(|value| matches!(value, Value::None)) {
        FailureCode::NotThere
    } else {
        FailureCode::WrongKind
    };
    let mut failure = Failure::by_language(code, message);
    // Of several values no one alone is the matter.
    if let [given] = given {
        failure.about = Some(Box::new(About::given_alone(KindSet::one(given.kind()))));
    }
    failure
}

/// The same failure of one value, where the kinds that are taken are known.
#[cold]
pub(crate) fn wrong_kind_of(given: &Value, takes: KindSet, message: String) -> Box<Failure> {
    let about = About::kinds(takes, KindSet::one(given.kind()));
    wrong_kind(&[given], message).about(about)
}

/// The most characters of a word or a name of the data that a message writes.
const SHORT: usize = 100;

/// A word or a name that the data holds, as a message writes it: whole, or where it is
/// long its first characters and `…`. A message goes to a terminal, into a log and to an
/// agent, and what is wrong with a word is seen from how it begins.
pub(crate) fn in_short(word: &str) -> Cow<'_, str> {
    match word.char_indices().nth(SHORT) {
        Some((end, _)) => Cow::Owned(format!("{}…", &word[..end])),
        None => Cow::Borrowed(word),
    }
}

impl FailureCode {
    /// Whether a failure with this code is one that `??` takes: the data has not got
    /// what was asked for. Every other failure is the value's own.
    pub(crate) fn is_absence(&self) -> bool {
        matches!(self, Self::NotThere | Self::BadInput)
    }

    /// The code as it is written.
    pub fn as_str(&self) -> &str {
        match self {
            Self::NotThere => "not_there",
            Self::WrongKind => "wrong_kind",
            Self::BadInput => "bad_input",
            Self::OutOfRange => "out_of_range",
            Self::Refused => "refused",
            Self::Limit => "limit",
            Self::BadArguments => "bad_arguments",
            Self::Failed => "failed",
            Self::Timeout => "timeout",
            Self::Other(code) => code,
        }
    }

    /// The code that a word names.
    pub fn named(code: &str) -> Self {
        match code {
            "not_there" => Self::NotThere,
            "wrong_kind" => Self::WrongKind,
            "bad_input" => Self::BadInput,
            "out_of_range" => Self::OutOfRange,
            "refused" => Self::Refused,
            "limit" => Self::Limit,
            "bad_arguments" => Self::BadArguments,
            "failed" => Self::Failed,
            "timeout" => Self::Timeout,
            other => Self::Other(other.into()),
        }
    }
}

/// The code as it is written, [`FailureCode::as_str`].
impl fmt::Display for FailureCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The message of the failure that a run ends with where its host answers what the
/// run did not ask. A host that checks itself looks for it.
pub const NOT_ASKED: &str = "the host answered what the run did not ask";

/// A failure.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Failure {
    /// Its code.
    pub code: FailureCode,
    /// What went wrong, for a person.
    pub message: String,
    /// What the action gave, if it gave anything.
    pub result: Value,
    /// Whether the same call would fail again, so that a `retry` does not try it.
    pub is_final: bool,
    /// The step of a run that failed with it, once nothing took the failure: the
    /// innermost such step. A failure that a host or a value makes has none yet.
    pub at: Option<Origin>,
    /// Who gave it: a failure that a host makes is the host's.
    pub by: By,
    /// What it is about, where the language made it and knows: parts that are of the
    /// text and of the schemas, and never of the data.
    pub about: Option<Box<About>>,
}

/// A value, or the failure in its place. The failure lies behind a pointer, so that
/// what is handed back is as small as a value.
pub type Fallible<T> = Result<T, Box<Failure>>;

/// The code and the message, as `not_there: the list has no element 4`. Where the
/// failure stands and what its action gave are not written.
impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for Failure {}

impl Failure {
    /// A failure of the host, with a code and a message. `bad_arguments`, `refused` and
    /// `limit` are final: the same call would meet them again.
    pub fn new(code: FailureCode, message: impl Into<String>) -> Box<Self> {
        let is_final = matches!(
            code,
            FailureCode::BadArguments | FailureCode::Refused | FailureCode::Limit
        );
        Box::new(Self {
            code,
            message: message.into(),
            result: Value::None,
            is_final,
            at: None,
            by: By::Host,
            about: None,
        })
    }

    /// The failure of what passes a limit of the place that the host counts itself, by the
    /// name that the place gives the limit: `kept`, for what outlasts a run. It is a
    /// failure of the language, whoever counts.
    pub fn of_limit(name: &str, most: u64, message: impl Into<String>) -> Box<Self> {
        Self::by_language(FailureCode::Limit, message).about(About::limit(name, most))
    }

    /// The failure of a run that makes more calls than its place gives it.
    #[cold]
    pub(crate) fn of_calls(most: u64) -> Box<Self> {
        let message = format!("the run passed the limit of {most} calls");
        Self::of_limit("calls", most, message)
    }

    /// A failure that the language has where a step or a value fails.
    pub(crate) fn by_language(code: FailureCode, message: impl Into<String>) -> Box<Self> {
        let mut failure = Self::new(code, message);
        failure.by = By::Language;
        failure
    }

    /// The same failure with the parts of what it is about.
    pub(crate) fn about(mut self: Box<Self>, about: About) -> Box<Self> {
        self.about = Some(Box::new(about));
        self
    }

    /// The failure as the record `failed` of the block after `else`: `code`, `message`,
    /// `result` where the action gave something, and `final`.
    pub fn to_value(&self) -> Value {
        let mut record = Record::default();
        record.set("code".into(), Value::text(self.code.as_str()));
        record.set("message".into(), Value::text(self.message.as_str()));
        if !matches!(self.result, Value::None) {
            record.set("result".into(), self.result.clone());
        }
        record.set("final".into(), Value::bool(self.is_final));
        Value::Record(record)
    }

    /// The failure that `fail VALUE` makes. With a text, the code is `failed` and the
    /// text is the message. With a record, the failure is that record: `code`, a word
    /// in lower case, `message`, a text, and `result` and `final` where it has them.
    /// Another kind of value is `wrong_kind`, which is a failure of the language: each
    /// other one is the script's.
    pub(crate) fn from_value(value: &Value) -> Box<Self> {
        let wrong = |what: &str| {
            Self::by_language(
                FailureCode::WrongKind,
                format!("`fail` takes a text, or a record with `code` and `message`: {what}"),
            )
        };
        match value {
            Value::Text(text) => {
                let mut failure = Self::new(FailureCode::Failed, text.as_str());
                failure.by = By::Script;
                failure
            }
            Value::Record(record) => {
                let code = match record.get_str("code") {
                    // No `else` takes a limit, so no file makes one.
                    Some(Value::Text(code)) if code.as_str() == "limit" => {
                        return wrong("`limit` is the code of a limit of the language alone");
                    }
                    Some(Value::Text(code)) if is_code(code) => FailureCode::named(code.as_str()),
                    Some(_) => return wrong("its `code` is no word in lower case"),
                    None => return wrong("the record has no `code`"),
                };
                let message = match record.get_str("message") {
                    Some(Value::Text(message)) => message.as_str().to_owned(),
                    None | Some(Value::None) => String::new(),
                    Some(_) => return wrong("its `message` is no text"),
                };
                let mut failure = Self::new(code, message);
                failure.by = By::Script;
                if let Some(result) = record.get_str("result") {
                    failure.result = result.clone();
                }
                match record.get_str("final") {
                    Some(Value::Bool(_)) | None => {}
                    Some(_) => return wrong("its `final` is no bool"),
                }
                if let Some(is_final) = record.get_str("final") {
                    failure.is_final = is_final.holds();
                }
                failure
            }
            other => wrong(&format!("this is a {}", other.kind().as_str())),
        }
    }
}

/// Whether a text is a code: a word in lower case, as `no_program`.
pub(crate) fn is_code(code: &Text) -> bool {
    let mut bytes = code.as_str().bytes();
    bytes.next().is_some_and(|first| first.is_ascii_lowercase())
        && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

/// The work of one value, or of one run between two waits: the units that it has
/// counted, against the limit of its place, and the sizes that its values may have.
///
/// A host may give the work of a run a word to look at, by which it ends a run that
/// computes and asks it for nothing. The word is looked at every 1,048,576 units,
/// where a count passes `bound`, which is then the nearer of the limit and the next
/// look. So a count compares with one number, as it does without a word.
///
/// What a count does past `bound` is a function of its own, which the count ends
/// with. Two shapes of it were counted by their instructions on the seven programs of
/// the engine's measurement, and this one took fewer on the loops.
#[derive(Clone, Debug)]
pub struct Work {
    units: u64,
    /// What a count is held against: the limit of the place, or the next look at the
    /// word of the host where that comes first.
    bound: u64,
    /// The most units, where the place sets them.
    most: u64,
    limits: Limits,
    /// What few works have from outside.
    outside: Outside,
    /// The units with which the work ends as at that word, where a host said so.
    ends_at: u64,
    /// Whether it made bytes that are a part of others, and are not their own.
    parts: bool,
    /// The `return` of a step that was done as a whole, which that step does not say. It is
    /// kept where parts of bytes were made: what the run gives may pass a limit there.
    returned: Option<(u32, u32)>,
}

/// What the work of a run has from its host, and from the run that it is a use of. It is one
/// field, and the two kinds of a [`StopWord`] stand in it side by side: a value, whose work has
/// nothing of it, then asks once where it ends whether anything is to be let go.
#[derive(Clone, Debug)]
enum Outside {
    Nothing,
    /// The word of the host.
    Lasting(&'static AtomicBool),
    Shared(Arc<AtomicBool>),
    /// What the run has together with its uses in other threads, and the part of it that this
    /// work has drawn: `most` ends with that part, and a count that passes it draws the next.
    Purse(Box<Drawn>),
}

impl Outside {
    fn of(stop: Option<StopWord>) -> Self {
        match stop {
            None => Self::Nothing,
            Some(StopWord(Flag::Lasting(word))) => Self::Lasting(word),
            Some(StopWord(Flag::Shared(word))) => Self::Shared(word),
        }
    }

    /// The word of the host, where it gave one.
    fn stop(&self) -> Option<StopWord> {
        match self {
            Self::Nothing => None,
            Self::Lasting(word) => Some(StopWord(Flag::Lasting(word))),
            Self::Shared(word) => Some(StopWord(Flag::Shared(Arc::clone(word)))),
            Self::Purse(drawn) => drawn.stop.clone(),
        }
    }

    /// The flag of that word.
    fn word(&self) -> Option<&AtomicBool> {
        match self {
            Self::Nothing => None,
            Self::Lasting(word) => Some(word),
            Self::Shared(word) => Some(word),
            Self::Purse(drawn) => drawn.stop.as_ref().map(StopWord::word),
        }
    }

    fn drawn(&self) -> Option<&Drawn> {
        match self {
            Self::Purse(drawn) => Some(drawn),
            _ => None,
        }
    }

    fn drawn_mut(&mut self) -> Option<&mut Drawn> {
        match self {
            Self::Purse(drawn) => Some(drawn),
            _ => None,
        }
    }
}

/// The part of a purse that the work of a run has.
#[derive(Debug)]
struct Drawn {
    purse: Purse,
    /// The word of the host, where it gave one.
    stop: Option<StopWord>,
    /// Whether it is of the tenth of the deferred steps.
    deferred: bool,
    /// Whether what is counted now is of deferred steps. Once another use has reached a limit,
    /// these go on with the tenth, as they would in turns.
    put_off: bool,
    /// How many units were drawn last, and were not given back.
    part: u64,
}

impl Drawn {
    fn gives_back(&mut self, left: u64) {
        let part = std::mem::take(&mut self.part);
        if part > 0 {
            self.purse.give_back(self.deferred, part, left);
        }
    }
}

impl Clone for Drawn {
    /// Another work on the same purse, which has drawn nothing of it yet.
    fn clone(&self) -> Self {
        Self {
            purse: self.purse.clone(),
            stop: self.stop.clone(),
            deferred: self.deferred,
            put_off: self.put_off,
            part: 0,
        }
    }
}

impl Drop for Drawn {
    /// Work that is let go in the middle has spent its part, so that nobody waits for it.
    fn drop(&mut self) {
        self.gives_back(0);
    }
}

/// The word by which a host ends a run that computes and asks it for nothing, set from
/// another thread or at a signal: a flag that lives as long as the program, or one that
/// the host shares with its runs. Both become one with `into()`, which
/// [`crate::Run::stop_at`] does itself.
///
/// A signal handler sets a flag of the first kind. A host with several runs at a time,
/// each of which it ends alone, gives each run a flag of the second kind.
#[derive(Clone, Debug)]
pub struct StopWord(Flag);

#[derive(Clone, Debug)]
enum Flag {
    Lasting(&'static AtomicBool),
    Shared(Arc<AtomicBool>),
}

impl StopWord {
    fn word(&self) -> &AtomicBool {
        match &self.0 {
            Flag::Lasting(word) => word,
            Flag::Shared(word) => word,
        }
    }

    pub(crate) fn is_set(&self) -> bool {
        self.word().load(Ordering::Relaxed)
    }
}

impl From<&'static AtomicBool> for StopWord {
    fn from(word: &'static AtomicBool) -> Self {
        Self(Flag::Lasting(word))
    }
}

impl From<Arc<AtomicBool>> for StopWord {
    fn from(word: Arc<AtomicBool>) -> Self {
        Self(Flag::Shared(word))
    }
}

/// How many units are counted between two looks at the word of a host.
const SLICE: u64 = 1 << 20;

impl Work {
    /// Work with the limits of a place: its units, where it sets them, and the sizes of
    /// its values.
    pub fn new(units: Option<u64>, limits: Limits) -> Self {
        let most = units.unwrap_or(u64::MAX);
        Self {
            units: 0,
            bound: most,
            most,
            limits,
            outside: Outside::Nothing,
            ends_at: u64::MAX,
            parts: false,
            returned: None,
        }
    }

    /// The work draws what it counts from here on out of a purse, in which there is what it
    /// may still count.
    pub(crate) fn draws_on(&mut self, purse: Purse, deferred: bool) {
        self.most = self.units;
        self.bound = self.units;
        let stop = self.outside.stop();
        self.outside = Outside::Purse(Box::new(Drawn {
            purse,
            stop,
            deferred,
            put_off: false,
            part: 0,
        }));
    }

    /// Says whether what is counted from here on is of deferred steps, which matters to work
    /// with a purse alone.
    #[inline]
    pub(crate) fn puts_off(&mut self, put_off: bool) {
        if let Some(drawn) = self.outside.drawn_mut() {
            drawn.put_off = put_off;
        }
    }

    pub(crate) fn has_purse(&self) -> bool {
        self.outside.drawn().is_some()
    }

    /// Whether the work draws on the tenth of the deferred steps.
    pub(crate) fn is_of_the_tenth(&self) -> bool {
        self.outside.drawn().is_some_and(|drawn| drawn.deferred)
    }

    /// Draws a call out of the purse, where the work has one.
    pub(crate) fn draws_a_call(&self) -> bool {
        (self.outside.drawn()).is_some_and(|drawn| drawn.purse.call(drawn.deferred, drawn.put_off))
    }

    /// The failure of a call that was not drawn, where the place gives the run so many: of the
    /// units, where another use has spent the last of these and the run is over by that.
    pub(crate) fn has_no_call(&self, most: u64) -> Box<Failure> {
        let is_over = |drawn: &Drawn| {
            let is_of_the_steps = !drawn.deferred && !drawn.put_off;
            is_of_the_steps && drawn.purse.reached() == Some(Reached::Units)
        };
        if self.outside.drawn().is_some_and(is_over) {
            return self.spent();
        }
        Failure::of_calls(most)
    }

    /// The units that it may still count.
    pub(crate) fn left(&self) -> u64 {
        self.most.saturating_sub(self.units)
    }

    /// Gives back what it has drawn and not counted. The next count draws anew.
    pub(crate) fn gives_back(&mut self) {
        if let Some(drawn) = self.outside.drawn_mut() {
            let left = self.most.saturating_sub(self.units);
            self.most -= left;
            self.bound = self.bound.min(self.most);
            drawn.gives_back(left);
        }
    }

    /// The work is without its purse from here on: with the units that the run and its uses
    /// have counted together, of the most that they may count.
    pub(crate) fn settles(&mut self, units: u64, most: u64) {
        self.gives_back();
        self.outside = Outside::of(self.outside.stop());
        self.units = units;
        self.most = most;
        // The next count looks where the next look at the word of the host is.
        self.bound = self.units.min(most);
    }

    /// Whether bytes were made that may still be a part of others: these are looked for in
    /// what leaves the run, and in a run without them nothing is.
    #[inline]
    pub(crate) fn has_parts(&self) -> bool {
        self.parts
    }

    /// Says that such bytes were made. That holds for all of the run from then on.
    pub(crate) fn made_a_part(&mut self) {
        self.parts = true;
    }

    /// This work in the place of another one of the same run, whose units are counted anew:
    /// what the run holds is the same.
    pub(crate) fn in_place_of(mut self, before: &Self) -> Self {
        self.parts = before.parts;
        self
    }

    /// The `return` at this step of a block has ended a step that is done as a whole.
    #[cold]
    pub(crate) fn returns_at(&mut self, step: (u32, u32)) {
        self.returned = Some(step);
    }

    /// Where the `return` stood that ended the last such step, which is said once.
    pub(crate) fn take_returned(&mut self) -> Option<(u32, u32)> {
        self.returned.take()
    }

    /// The same work, which looks at a word of the host from here on where there is
    /// one: once the word is set, the next look fails the work with `limit`, as work
    /// that has passed its units fails. The word stays set until the run takes it,
    /// with [`Work::take_stopped`].
    pub(crate) fn watching(mut self, stop: Option<StopWord>) -> Self {
        self.bound = match stop {
            Some(_) => self.most.min(self.units.saturating_add(SLICE)),
            None => self.most,
        };
        match &mut self.outside {
            Outside::Purse(drawn) => drawn.stop = stop,
            outside => *outside = Outside::of(stop),
        }
        self
    }

    /// The same work, which ends once so many units are counted as it does where a look
    /// finds the word of the host set. It is said last.
    pub(crate) fn ending_at(mut self, units: Option<u64>) -> Self {
        self.ends_at = units.unwrap_or(u64::MAX);
        self.bound = self.bound.min(self.ends_at.saturating_sub(1));
        self
    }

    /// Whether the word of the host is set, which is put back with this. A run asks
    /// when a failure of a limit has come: with the word set, the host has ended the
    /// run, whether a look of this work found the word or the host gave the failure
    /// itself, as from a fact that waited.
    pub(crate) fn take_stopped(&mut self) -> bool {
        let at_units = self.units >= self.ends_at;
        if at_units {
            self.ends_at = u64::MAX;
        }
        let word = self.outside.word();
        word.is_some_and(|word| word.swap(false, Ordering::Relaxed)) || at_units
    }

    /// The units that were counted.
    pub fn units(&self) -> u64 {
        self.units
    }

    /// The same work with so many units counted: what a run counts on from, where
    /// another run of its use counted them. It is said before [`Work::watching`],
    /// which says where the next look at the word of a host is.
    pub(crate) fn counted(mut self, units: u64) -> Self {
        self.units = units;
        self
    }

    /// Counts units, and fails with `limit` past the limit of the place.
    #[inline]
    pub fn count(&mut self, units: u64) -> Fallible<()> {
        self.units = self.units.saturating_add(units);
        if self.units > self.bound {
            return self.at_bound();
        }
        Ok(())
    }

    /// Whether so many units more pass nothing that a count is held against: not the limit
    /// of the place, and not the place of the next look at the word of the host.
    #[inline]
    pub(crate) fn is_free_for(&self, units: u64) -> bool {
        self.units.saturating_add(units) <= self.bound
    }

    /// Whether so many units more are within the limit of the place.
    pub(crate) fn has_room(&self, units: u64) -> bool {
        self.units.saturating_add(units) <= self.most
            || (self.outside.drawn()).is_some_and(|drawn| drawn.purse.has(drawn.deferred, units))
    }

    /// A count has passed what it is held against: the limit of the place, or only
    /// the place of the next look at the word of the host.
    #[cold]
    #[inline(never)]
    fn at_bound(&mut self) -> Fallible<()> {
        if self.units > self.most {
            return self.draw();
        }
        self.look()
    }

    /// A count has passed the units that are at hand. Work with a purse draws more of them, and
    /// has passed the limit of the place where nothing is left.
    #[cold]
    #[inline(never)]
    fn draw(&mut self) -> Fallible<()> {
        let Some(drawn) = self.outside.drawn_mut() else {
            return Err(self.spent());
        };
        let mut part = std::mem::take(&mut drawn.part);
        let need = self.units - self.most;
        let stop = drawn.stop.as_ref();
        let drew = loop {
            match drawn.purse.draw(drawn.deferred, part, need, stop) {
                Err(Spent::Before) if drawn.put_off => {
                    drawn.deferred = true;
                    part = 0;
                }
                drew => break drew,
            }
        };
        match drew {
            Ok(part) => {
                drawn.part = part;
                self.most = self.most.saturating_add(part);
                self.look()
            }
            Err(Spent::All | Spent::Before) => Err(self.spent()),
            Err(Spent::Stopped) => Err(self.limit("the host ended the run".to_owned())),
        }
    }

    /// Looks at the word of the host. With the word set, the work fails with `limit`,
    /// and the word stays set for the run to take. Without, the next look is a slice
    /// further on.
    #[cold]
    #[inline(never)]
    fn look(&mut self) -> Fallible<()> {
        let word = self.outside.word();
        if word.is_some_and(|word| word.load(Ordering::Relaxed)) || self.units >= self.ends_at {
            return Err(self.limit("the host ended the run".to_owned()));
        }
        let next = self.units.saturating_add(SLICE);
        self.bound = self.most.min(next).min(self.ends_at.saturating_sub(1));
        Ok(())
    }

    #[cold]
    fn limit(&self, message: String) -> Box<Failure> {
        Failure::by_language(FailureCode::Limit, message)
    }

    /// The failure of work that passed the limit of its units. Like the other failures
    /// of a limit, it is made outside what counts and checks, which every step does.
    #[cold]
    #[inline(never)]
    fn spent(&self) -> Box<Failure> {
        let most = match self.outside.drawn() {
            // Another use has made the last call, and this one is over with the run.
            Some(drawn) if !drawn.deferred && drawn.purse.reached() == Some(Reached::Calls) => {
                return Failure::of_calls(drawn.purse.most_calls());
            }
            Some(drawn) => drawn.purse.most_units(drawn.deferred),
            None => self.most,
        };
        self.limit(format!("the work passed the limit of {most} units"))
            .about(About::limit("units", most))
    }

    #[cold]
    #[inline(never)]
    fn too_long(&self, bytes: usize) -> Box<Failure> {
        self.limit(format!(
            "a text of {bytes} bytes is over the limit of {}",
            self.limits.text
        ))
        .about(About::limit("text", self.limits.text))
    }

    /// The failure of bytes that would be made, more than a value may have: how many they are
    /// in the end is not known.
    #[cold]
    pub(crate) fn gives_too_much(&self) -> Box<Failure> {
        let most = self.limits.text;
        self.limit(format!("the result is over the limit of {most} bytes"))
            .about(About::limit("text", most))
    }

    #[cold]
    #[inline(never)]
    fn too_many(&self, elements: usize) -> Box<Failure> {
        self.limit(format!(
            "{elements} elements are over the limit of {}",
            self.limits.list
        ))
        .about(About::limit("list", self.limits.list))
    }

    /// Counts units that the text counts one at a time, all at once: those of the
    /// nodes that were entered since the last count. Past the limit of the place it
    /// fails as [`Work::count`] does at the first of them that passes it, and the
    /// units are those that were counted there.
    #[inline]
    pub(crate) fn count_entered(&mut self, units: u64) -> Fallible<()> {
        let before = self.units;
        self.units = before.saturating_add(units);
        if self.units > self.bound {
            return self.entered_at_bound(before);
        }
        Ok(())
    }

    #[cold]
    #[inline(never)]
    fn entered_at_bound(&mut self, before: u64) -> Fallible<()> {
        if self.units > self.most {
            if self.has_purse() {
                return self.draw();
            }
            return Err(self.passed(before));
        }
        self.look()
    }

    /// Counts units where that stays within the limit of the place, and says whether
    /// it did: nothing is counted where it does not.
    #[inline]
    pub(crate) fn count_within(&mut self, units: u64) -> bool {
        // Past the next look at the word of the host as past the limit: what counts
        // so has a slower way beside it, which counts with a look.
        match self.units.checked_add(units) {
            Some(counted) if counted <= self.bound => {
                self.units = counted;
                true
            }
            _ => false,
        }
    }

    #[cold]
    #[inline(never)]
    fn passed(&mut self, before: u64) -> Box<Failure> {
        self.units = before.max(self.most).saturating_add(1);
        self.spent()
    }

    /// Counts a text that an operation or a function goes through: a unit for each 64
    /// bytes, or part of 64 bytes.
    #[inline]
    pub fn through_text(&mut self, bytes: usize) -> Fallible<()> {
        self.count((bytes as u64).div_ceil(64))
    }

    /// The most bytes that a text may have.
    pub(crate) fn most_text(&self) -> usize {
        usize::try_from(self.limits.text).unwrap_or(usize::MAX)
    }

    /// Fails with `limit` where a text of so many bytes is longer than a text may be.
    #[inline]
    pub(crate) fn text_fits(&self, bytes: usize) -> Fallible<()> {
        if bytes as u64 > self.limits.text {
            return Err(self.too_long(bytes));
        }
        Ok(())
    }

    /// Fails with `limit` where a list of so many elements, or a record of so many
    /// fields, has more than it may have.
    #[inline]
    pub fn list_fits(&self, elements: usize) -> Fallible<()> {
        if elements as u64 > self.limits.list {
            return Err(self.too_many(elements));
        }
        Ok(())
    }

    /// Counts a text that is made, which must not be longer than the limit of a text.
    #[inline]
    pub(crate) fn make_text(&mut self, bytes: usize) -> Fallible<()> {
        self.text_fits(bytes)?;
        self.through_text(bytes)
    }

    /// Counts the elements of a list or the fields of a record that is made, which must
    /// not be more than the limit of a list.
    #[inline]
    pub(crate) fn make_list(&mut self, elements: usize) -> Fallible<()> {
        self.list_fits(elements)?;
        self.count(elements as u64)
    }

    /// The limits of the place.
    pub fn limits(&self) -> Limits {
        self.limits
    }

    /// Whether the units that were counted are past the limit of the place.
    pub(crate) fn is_spent(&self) -> bool {
        self.units > self.most
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_is_as_small_as_a_value_to_hand_back() {
        assert_eq!(size_of::<Fallible<Value>>(), 16);
        assert_eq!(size_of::<Fallible<()>>(), 8);
    }

    #[test]
    fn the_record_of_a_failure_and_the_failure_of_a_record() {
        let failure = Failure::new(FailureCode::NotThere, "no field `a`");
        let Value::Record(record) = failure.to_value() else {
            panic!()
        };
        let names: Vec<&str> = record.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["code", "message", "final"]);
        // `fail failed` passes a failure on as it came.
        let again = Failure::from_value(&failure.to_value());
        assert_eq!(
            (again.code.clone(), again.message.as_str(), again.is_final),
            (FailureCode::NotThere, "no field `a`", false)
        );
        assert!(Failure::new(FailureCode::Limit, "").is_final);
        let failed = Failure::from_value(&Value::text("no"));
        assert_eq!(
            (failed.code.as_str(), failed.message.as_str()),
            ("failed", "no")
        );
        let mut own = Record::default();
        own.set("code".into(), Value::text("no_program"));
        own.set("result".into(), Value::Int(7));
        own.set("final".into(), Value::bool(true));
        let own = Failure::from_value(&Value::Record(own));
        assert_eq!(
            (own.code.as_str(), own.message.as_str(), own.is_final),
            ("no_program", "", true)
        );
        assert!(own.result.equals(&Value::Int(7)));
        // Another kind of value, and a record that is no failure, are `wrong_kind`.
        assert_eq!(
            Failure::from_value(&Value::Int(1)).code,
            FailureCode::WrongKind
        );
        let mut bad = Record::default();
        bad.set("code".into(), Value::text("Not A Word"));
        assert_eq!(
            Failure::from_value(&Value::Record(bad)).code,
            FailureCode::WrongKind
        );
        assert_eq!(
            Failure::from_value(&Value::Record(Record::default())).code,
            FailureCode::WrongKind
        );
    }

    #[test]
    fn work_is_counted_against_the_limits_of_its_place() {
        let mut work = Work::new(Some(10), Limits::default());
        assert!(work.count(4).is_ok() && work.through_text(65).is_ok());
        assert_eq!(work.units(), 6);
        assert!(work.count(4).is_ok());
        let over = work.count(1).unwrap_err();
        assert_eq!(
            (over.code.clone(), over.is_final),
            (FailureCode::Limit, true)
        );
        let mut free = Work::new(None, Limits::default());
        assert!(free.count(u64::MAX).is_ok() && free.count(u64::MAX).is_ok());
        assert_eq!(
            free.make_text((1 << 20) + 1).unwrap_err().code,
            FailureCode::Limit
        );
        assert!(free.make_text(1 << 20).is_ok());
        assert_eq!(
            free.make_list(100_001).unwrap_err().code,
            FailureCode::Limit
        );
    }
}

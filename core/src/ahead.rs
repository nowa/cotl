//! The kinds that are known ahead (RFC 0017, "The language: kinds known ahead"): a use
//! that cannot go well, whatever happens while the file runs, is told when it is read.
//!
//! Of each value it is worked out which kinds it may have. A use is an error where a
//! value may have no kind that is taken there. `none` is never the reason: what is given
//! `none` where none is taken fails with `not_there`, and `??` may stand behind it for
//! just that. Of a parameter that may be left out one thing is told all the same, as a
//! warning: [`left_out`].
//!
//! A pack says what its facts are and what its actions give, and its word is taken here.
//! It must be taken nowhere else: the engine counts on [`crate::kinds`], which holds
//! where a host gives something else than its pack says. How what is known goes on from
//! one value to the next is [`crate::flow`], for both.

use std::cell::{OnceCell, RefCell};
use std::cmp::Ordering;
use std::rc::Rc;
use std::sync::OnceLock;

use self::declared::Parts;
pub(crate) use self::declared::Shapes;
use crate::about::{About, Spot};
use crate::engine::WHATS;
use crate::finding::{Code, Found, Kept};
use crate::flow::{Domain, Flow, Var, Write};
use crate::form::{At, BlockAt, Call, Callee, Else, FieldKey, Form, NO_PART, Node, Param, Part};
use crate::form::{PatternUse, Step, Told, Tries};
use crate::functions::{
    BASE_AND_DIGITS, FUNCTIONS, Function, KindSet, ORDERED, TEXTS_OF_BYTES, Takes,
    brackets_missing, hint_of,
};
use crate::host::{Host, Mounted};
use crate::names::{NEAR_WORK, kinds_taken, taken};
use crate::ops;
use crate::pack::{Action, Fact, Kinds, Schema};
use crate::reads::Declaration;
use crate::span::Span;
use crate::tables::{HashMap, HashSet};
use crate::tree::{Operator, Quantity};
use crate::untyped::Untyped;
use crate::value::{Kind, Value};

const NONE: KindSet = KindSet::one(Kind::None);
const BOOL: KindSet = KindSet::one(Kind::Bool);
const INT: KindSet = KindSet::one(Kind::Int);
const NUM: KindSet = KindSet::one(Kind::Num);
const NUMBER: KindSet = INT.with(NUM);
const DURATION: KindSet = KindSet::one(Kind::Duration);
const TEXT: KindSet = KindSet::one(Kind::Text);
const TIME: KindSet = KindSet::one(Kind::Time);
const BYTES: KindSet = KindSet::one(Kind::Bytes);
const LIST: KindSet = KindSet::one(Kind::List);
const RECORD: KindSet = KindSet::one(Kind::Record);
/// The kinds that have no parts, but for `none`.
const SCALAR: KindSet = KindSet::ANY.without(LIST).without(RECORD).without(NONE);
/// What a part of its own kind is sought in.
const PARTED: KindSet = TEXT.with(BYTES);
/// What is written as text inside another.
const SHOWN: KindSet = KindSet::SHOWN;

/// The kinds that a value may have. With none at all, nothing gives it a value: what
/// reads it is never reached, or fails before.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Said<'h> {
    kinds: KindSet,
    within: Within<'h>,
}

/// What is known of the parts of a value, where it is a list or a record.
#[derive(Clone, Copy, Debug)]
enum Within<'h> {
    /// It has none that were written yet.
    Nothing,
    /// The kinds of the elements of a list, and the parts of those that have some.
    Elements(KindSet, Parts),
    /// The parts of a value that a type of a file has read, or that came from JSON.
    Parts(Parts),
    /// The type that a pack gives the value.
    Of(&'h Schema),
    /// Any.
    Any,
}

impl PartialEq for Within<'_> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Nothing, Self::Nothing) | (Self::Any, Self::Any) => true,
            (Self::Elements(one, parts), Self::Elements(other, others)) => {
                one == other && parts == others
            }
            (Self::Parts(one), Self::Parts(other)) => one == other,
            (Self::Of(one), Self::Of(other)) => std::ptr::eq(*one, *other),
            _ => false,
        }
    }
}

impl Within<'_> {
    fn or(self, other: Self) -> Self {
        match (self, other) {
            (Self::Nothing, one) | (one, Self::Nothing) => one,
            (Self::Elements(one, parts), Self::Elements(other, others)) => {
                Self::Elements(one.with(other), parts.or(others))
            }
            (Self::Parts(one), Self::Parts(other)) => match one.or(other) {
                all if all.is_any() => Self::Any,
                all => Self::Parts(all),
            },
            // An empty list has nothing that the other has not.
            (Self::Elements(KindSet::EMPTY, _), one @ Self::Parts(_))
            | (one @ Self::Parts(_), Self::Elements(KindSet::EMPTY, _)) => one,
            (one, other) if one == other => one,
            _ => Self::Any,
        }
    }
}

impl<'h> Said<'h> {
    const NOTHING: Self = Self {
        kinds: KindSet::EMPTY,
        within: Within::Nothing,
    };
    const ANY: Self = Self::of(KindSet::ANY);

    /// A value of these kinds, of whose parts nothing is known, where it can have some.
    const fn of(kinds: KindSet) -> Self {
        let has_none = !kinds.meets(LIST.with(RECORD)) && kinds.meets(KindSet::ANY);
        Self {
            kinds,
            within: if has_none {
                Within::Nothing
            } else {
                Within::Any
            },
        }
    }

    /// A list whose elements have these kinds.
    const fn list(elements: KindSet) -> Self {
        let has_none = !elements.meets(LIST.with(RECORD));
        let parts = if has_none { Parts::NONE } else { Parts::ANY };
        Self {
            kinds: LIST,
            within: Within::Elements(elements, parts),
        }
    }

    /// A list of such elements. Of what stands in a list inside it nothing is known.
    const fn list_of(element: Self) -> Self {
        Self {
            kinds: LIST,
            within: Within::Elements(element.kinds, element.parts()),
        }
    }

    /// The parts of the value as an element of a list.
    const fn parts(self) -> Parts {
        match self.within {
            Within::Nothing => Parts::NONE,
            Within::Parts(parts) => parts,
            Within::Elements(..) | Within::Of(_) | Within::Any => Parts::ANY,
        }
    }

    #[inline]
    fn or(self, other: Self) -> Self {
        let kinds = self.kinds.with(other.kinds);
        match (self.within, other.within) {
            (Within::Nothing, Within::Nothing) | (Within::Any, Within::Any) => {
                Self { kinds, ..self }
            }
            (Within::Nothing, _) if self.kinds == KindSet::EMPTY => other,
            _ => self.or_with_parts(other),
        }
    }

    fn or_with_parts(self, other: Self) -> Self {
        // The type of a pack says what the value is, and not what one of two may be.
        let within = match (self.within, other.within) {
            (Within::Nothing, Within::Of(_)) if self.kinds.meets(SCALAR) => Within::Any,
            (Within::Of(_), Within::Nothing) if other.kinds.meets(SCALAR) => Within::Any,
            (one, other) => one.or(other),
        };
        Self {
            kinds: self.kinds.with(other.kinds),
            within,
        }
    }

    fn without_none(self) -> Self {
        Self {
            kinds: self.kinds.without(NONE),
            ..self
        }
    }

    fn written(value: &Value) -> Self {
        match value {
            Value::List(elements) => {
                Self::list(elements.iter().fold(KindSet::EMPTY, |all, one| {
                    all.with(KindSet::one(one.kind()))
                }))
            }
            other => Self::of(KindSet::one(other.kind())),
        }
    }

    /// A value of a type of a pack, at the word of the pack.
    fn typed(schema: &'h Schema) -> Self {
        if schema.fits_nothing() {
            return Self::NOTHING;
        }
        let mut kinds = kinds_of(schema.kinds);
        // A text that is a time comes as a time.
        if schema.is_time() {
            kinds = kinds.without(TEXT);
        }
        Self {
            kinds,
            within: Within::Of(schema),
        }
    }

    /// An element of the value, where it is a list.
    fn element(self, shapes: &Shapes) -> Self {
        if !self.kinds.has(Kind::List) {
            return Self::NOTHING;
        }
        match self.within {
            Within::Nothing => Self::NOTHING,
            Within::Elements(kinds, parts) => shapes.with_parts(kinds, parts),
            Within::Parts(parts) => shapes.element(parts),
            Within::Of(schema) => schema.items.as_deref().map_or(Self::ANY, Self::typed),
            Within::Any => Self::ANY,
        }
    }

    /// What stands in the value at a key: `xs[0]`, `r.name`. `name` is the key where it
    /// is written.
    fn part(self, key: Self, name: Option<&str>, shapes: &Shapes) -> Self {
        let mut found = Self::NOTHING;
        if key.kinds.has(Kind::Int) {
            if self.kinds.has(Kind::List) {
                found = found.or(self.element(shapes));
            }
            if self.kinds.has(Kind::Text) {
                found = found.or(Self::of(TEXT));
            }
            if self.kinds.has(Kind::Bytes) {
                found = found.or(Self::of(INT));
            }
        }
        if key.kinds.has(Kind::Text) {
            if self.kinds.has(Kind::Record) {
                found = found.or(match (self.within, name) {
                    (Within::Parts(parts), name) => shapes.field(parts, name),
                    (Within::Of(schema), Some(name)) => {
                        schema.property(name).map_or(Self::ANY, Self::typed)
                    }
                    _ => Self::ANY,
                });
            }
            if self.kinds.has(Kind::Time) {
                found = found.or(Self::of(INT));
            }
        }
        found
    }
}

/// The kinds of value that a type of JSON Schema takes. Between a value and JSON a
/// duration is a number, and a time and bytes are texts, as [`crate::fits`] has it.
pub(crate) fn kinds_of(types: Kinds) -> KindSet {
    let mut kinds = KindSet::EMPTY;
    for kind in Kind::ALL {
        let json = match kind {
            Kind::None => Kinds::NULL,
            Kind::Bool => Kinds::BOOLEAN,
            Kind::Int => Kinds::INTEGER,
            Kind::Num => Kinds::FRACTION,
            Kind::Duration => Kinds::DURATION,
            Kind::Text => Kinds::TEXT,
            Kind::Time => Kinds::TIME,
            Kind::Bytes => Kinds::BYTES,
            Kind::List => Kinds::ARRAY,
            Kind::Record => Kinds::OBJECT,
        };
        if types.meets(json) {
            kinds = kinds.with(KindSet::one(kind));
        }
    }
    kinds
}

/// What a type takes of the elements of a list, where it says that.
fn items_of(schema: &Schema) -> Option<Kinds> {
    schema.items.as_ref().map(|items| items.kinds)
}

/// What is known of the elements of a list that a function of the language gives.
#[derive(Clone, Copy, Debug)]
enum Elements {
    Of(KindSet),
    /// Those of the list that it is given first.
    Same,
    /// Of `min` and `max`, which give an element of the list that they are given first.
    One,
    /// Of `json.parse`: what no text of JSON says is in no part of it.
    Json,
    /// Of `split`: each is of the kind that it is given first, which is its list of parts.
    Parts,
    /// Of `join`, which gives what its `sep` is, and a text without one.
    BySep,
    /// Of `clamp`: it gives one of what it is given, whose kinds have an order together.
    OneOf,
    Unknown,
}

/// Which argument of a function is a list whose elements it takes only of some kinds, with
/// those kinds, where the table of the functions says in words alone what it does with
/// them. `kinds_at` gives the kinds of one of its arguments: `join` goes by its `sep`.
fn elements_of(
    function: &Function,
    kinds_at: impl Fn(usize) -> KindSet,
) -> Option<(usize, KindSet, &'static str)> {
    match function.name {
        "join" => {
            let sep = kinds_at(1);
            if sep == BYTES {
                let what = "`join` with bytes as its `sep` takes bytes in its list";
                return Some((0, BYTES, what));
            }
            let takes = if sep.has(Kind::Bytes) {
                SHOWN.with(BYTES)
            } else {
                SHOWN
            };
            Some((0, takes, "`join` writes each element of its list as text"))
        }
        "path.join" => Some((0, TEXT, "an element of `p` of `path.join` takes a text")),
        "sum" => Some((0, NUMBER, "`sum` adds numbers")),
        "bytes.of" => Some((0, INT, "`bytes.of` takes a list of ints")),
        "csv.text" => Some((
            0,
            RECORD.with(LIST),
            "`csv.text` writes a list of records or a list of lists",
        )),
        "without" => Some((1, TEXT, "an element of `names` of `without` takes a text")),
        _ => None,
    }
}

/// The kinds, and every number where a number is among them: an `int` and a `num` have an
/// order with one another.
fn with_every_number(kinds: KindSet) -> KindSet {
    if kinds.meets(NUMBER) {
        kinds.with(NUMBER)
    } else {
        kinds
    }
}

/// The kinds of a value that is one of several which have an order with one another, as
/// `clamp` gives it. A `num` among them makes every number a `num`, so it is an `int` where
/// each of them is one.
fn in_common(given: &[KindSet]) -> KindSet {
    let all = given.iter().fold(ORDERED, |all, kinds| all.and(*kinds));
    let numbers = given.iter().all(|kinds| kinds.meets(NUMBER));
    let with_num = numbers && given.iter().any(|kinds| kinds.has(Kind::Num));
    if with_num { all.with(NUM) } else { all }
}

/// What each function of the language gives, in the order of the table.
fn given_by_functions() -> &'static [(KindSet, Elements)] {
    static GIVEN: OnceLock<Vec<(KindSet, Elements)>> = OnceLock::new();
    GIVEN.get_or_init(|| {
        let given = FUNCTIONS.iter().map(|function| {
            let elements = match function.name {
                "range" | "random.numbers" | "bytes.list" => Elements::Of(INT),
                "lines" | "keys" | "path.ancestors" | "shell.words" | "shell.options" => {
                    Elements::Of(TEXT)
                }
                "split" => Elements::Parts,
                "join" => Elements::BySep,
                "entries" | "group" | "re.all" | "shell.calls" | "shell.seen" | "csv.parse" => {
                    Elements::Of(RECORD)
                }
                "csv.rows" => Elements::Of(LIST),
                "sort" | "reverse" | "unique" | "slice" | "random.order" => Elements::Same,
                "min" | "max" => Elements::One,
                "json.parse" => Elements::Json,
                "clamp" => Elements::OneOf,
                _ => Elements::Unknown,
            };
            (kinds_named(function.gives), elements)
        });
        given.collect()
    })
}

/// The kinds that the table of the functions names in a few words, as `int or num`.
fn kinds_named(words: &str) -> KindSet {
    if words == "any" {
        return KindSet::ANY;
    }
    let names = words.split([',', ' ']).filter(|word| !word.is_empty());
    let named = names.filter(|word| *word != "or").map(|word| {
        let kind = Kind::ALL.into_iter().find(|kind| kind.as_str() == word);
        kind.map_or(KindSet::ANY, KindSet::one)
    });
    named.fold(KindSet::EMPTY, KindSet::with)
}

/// Something that is done with two values, and takes only some kinds of them together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pairs {
    Arithmetic(Operator),
    /// `<`, `<=`, `>` and `>=`.
    Order,
    In,
    Starts,
    Ends,
    /// `a[k]` and `a.name`.
    Part,
    /// `set` of a place.
    Put,
}

impl Pairs {
    /// The kind that it gives for two kinds, or nothing where it does not take them.
    /// What gives a part of a value gives no kind that the two say: `bool` stands for it.
    fn gives(self, left: Kind, right: Kind) -> Option<Kind> {
        use Kind::{Bool, Bytes, Duration, Int, List, Num, Record, Text, Time};
        use Operator::{Add, Divide, Multiply, Remainder, Subtract};
        let number = |kind| matches!(kind, Int | Num);
        Some(match (self, left, right) {
            (Self::Arithmetic(Divide), left, right) if number(left) && number(right) => Num,
            (Self::Arithmetic(_), Int, Int) => Int,
            (Self::Arithmetic(_), left, right) if number(left) && number(right) => Num,
            (Self::Arithmetic(Add), Text, Text) => Text,
            (Self::Arithmetic(Add), Bytes, Bytes) => Bytes,
            (Self::Arithmetic(Add), List, List) => List,
            (Self::Arithmetic(Add), Time, Duration) | (Self::Arithmetic(Add), Duration, Time) => {
                Time
            }
            (Self::Arithmetic(Add | Subtract), Duration, Duration) => Duration,
            (Self::Arithmetic(Subtract), Time, Time) => Duration,
            (Self::Arithmetic(Subtract), Time, Duration) => Time,
            (Self::Arithmetic(Multiply | Divide), Duration, right) if number(right) => Duration,
            (Self::Arithmetic(Multiply), left, Duration) if number(left) => Duration,
            (Self::Arithmetic(Divide), Duration, Duration) => Num,
            (Self::Arithmetic(Add | Subtract | Multiply | Divide | Remainder), ..) => return None,
            (Self::Order, left, right) if number(left) && number(right) => Bool,
            (Self::Order, Text, Text)
            | (Self::Order, Duration, Duration)
            | (Self::Order, Time, Time) => Bool,
            (Self::In, _, List | Record) | (Self::In, Text, Text) | (Self::In, Bytes, Bytes) => {
                Bool
            }
            (Self::Starts | Self::Ends, Text, Text)
            | (Self::Starts | Self::Ends, Bytes, Bytes)
            | (Self::Starts | Self::Ends, List, List) => Bool,
            (Self::Part, Record | Time, Text) | (Self::Part, List | Text | Bytes, Int) => Bool,
            (Self::Put, Record, Text) | (Self::Put, List, Int) => Bool,
            _ => return None,
        })
    }

    /// What it takes, as a failure of it says while a file runs.
    const fn says(self) -> &'static str {
        match self {
            Self::Arithmetic(Operator::Add) => {
                "`+` takes two numbers, two texts, two lists or bytes on both sides, or a time or a duration and a duration"
            }
            Self::Arithmetic(Operator::Subtract) => {
                "`-` takes two numbers, two times, or a time or a duration and a duration"
            }
            Self::Arithmetic(Operator::Multiply) => {
                "`*` takes two numbers, or a duration and a number"
            }
            Self::Arithmetic(Operator::Divide) => {
                "`/` takes two numbers, a duration and a number, or two durations"
            }
            Self::Arithmetic(Operator::Remainder) => "`%` takes two numbers",
            Self::Order => "two numbers, two texts, two durations or two times have an order",
            Self::In => {
                "`in` asks a list for an element, a record for a key, and a text or bytes for a part of them"
            }
            Self::Starts => "`starts` takes two texts, two lists or bytes on both sides",
            Self::Ends => "`ends` takes two texts, two lists or bytes on both sides",
            Self::Part => {
                "a record has fields by their names, and a list, a text and bytes have places by whole numbers"
            }
            Self::Put => {
                "`set` changes a field of a record by its name, or an element of a list by its place"
            }
        }
    }

    /// The words of a finding, with what the two values are. Of a value that may have any
    /// kind nothing is said: the other is what does not fit.
    fn refuses(self, left: &str, right: &str) -> String {
        let says = self.says();
        let any = KindSet::ANY.without(NONE).to_string();
        if left.starts_with(&any) {
            return format!("{says}: one of the two is {right}");
        }
        if right.starts_with(&any) {
            return format!("{says}: one of the two is {left}");
        }
        match self {
            Self::Part => format!("{says}: {left} was asked for {right}"),
            Self::In => format!("{says}: {right} was asked for {left}"),
            _ => format!("{says}: these are {left} and {right}"),
        }
    }

    /// Whether it takes a value of some of these kinds with one of some of those. Where
    /// one of the two may only be `none`, or is never there, nothing is said of it.
    fn takes(self, left: KindSet, right: KindSet) -> bool {
        let (left, right) = (left.without(NONE), right.without(NONE));
        left == KindSet::EMPTY
            || right == KindSet::EMPTY
            || left
                .kinds()
                .any(|left| right.kinds().any(|right| self.gives(left, right).is_some()))
    }
}

/// What a file gives to one that uses it: of each of its `let`s, its functions and its
/// actions, by their numbers in its form.
#[derive(Debug, Default)]
pub(crate) struct Gives<'h> {
    lets: Vec<Said<'h>>,
    functions: Vec<Said<'h>>,
    actions: Vec<Said<'h>>,
}

struct Ahead<'h, 'e> {
    /// The host, where the findings of the file are asked for.
    host: Option<&'h Host>,
    /// The number that the form has among those that were loaded together.
    own: u32,
    /// What the files that this one uses give, by the numbers of their forms. What is
    /// not here may give any value.
    earlier: &'e [Gives<'h>],
    /// The types that the files write.
    shapes: &'e Shapes,
    /// The declared records that the form names.
    records: &'e [Rc<Declaration>],
    /// What was found of the values of its `match`es.
    matches: RefCell<matches::Matches>,
    /// The facts and the actions of packs that the form names, by their numbers in it.
    facts: Vec<Option<&'h Fact>>,
    actions: Vec<Option<&'h Action>>,
}

/// The file that a node names by the number of its form.
enum OfFile<'e, 'h> {
    Own,
    Used(&'e Gives<'h>),
    Unread,
}

impl<'h, 'e> Ahead<'h, 'e> {
    fn file(&self, form: u32) -> OfFile<'e, 'h> {
        if form == self.own {
            return OfFile::Own;
        }
        self.earlier
            .get(form as usize)
            .map_or(OfFile::Unread, OfFile::Used)
    }

    fn fact(&self, number: u32) -> Said<'h> {
        self.facts[number as usize].map_or(Said::ANY, |fact| Said::typed(&fact.kind))
    }

    /// What arithmetic gives.
    fn arithmetic(&self, operator: Operator, left: Said<'h>, right: Said<'h>) -> Said<'h> {
        let mut kinds = KindSet::EMPTY;
        for one in left.kinds.kinds() {
            for other in right.kinds.kinds() {
                if let Some(kind) = Pairs::Arithmetic(operator).gives(one, other) {
                    kinds = kinds.with(KindSet::one(kind));
                }
            }
        }
        if !kinds.has(Kind::List) {
            return Said::of(kinds);
        }
        // Two lists as one have the elements of both.
        let elements = (left.element(self.shapes)).or(right.element(self.shapes));
        Said {
            kinds,
            ..Said::list_of(elements)
        }
    }

    /// What the name after a call has.
    fn gave(&self, flow: &Flow<'_>, of: &[Said<'h>], call: &Call) -> Said<'h> {
        let one = match &call.action {
            Callee::OfPack { action, .. } => self.actions[*action as usize]
                .map_or(Said::ANY, |action| Said::typed(&action.gives)),
            Callee::OfFile { form, action, .. } => match self.file(*form) {
                OfFile::Own => of[flow.action(*action) as usize],
                OfFile::Used(earlier) => earlier.actions[*action as usize],
                OfFile::Unread => Said::ANY,
            },
        };
        let all = match &call.each {
            Some(_) => Said::list_of(one),
            None => one,
        };
        let goes_on = match call.otherwise {
            None => false,
            Some(Else::Pass) => true,
            Some(Else::Steps { block, .. }) => !flow.never_ends(block),
        };
        if goes_on {
            all.or(Said {
                kinds: NONE,
                within: Within::Nothing,
            })
        } else {
            all
        }
    }
}

impl<'h> Ahead<'h, '_> {
    /// One or the other of two values that have parts of their own.
    #[cold]
    #[inline(never)]
    fn either_record(&self, one: Said<'h>, other: Said<'h>) -> Said<'h> {
        let mut all = one.or(other);
        if let Some(parts) = self.joined(one.parts(), other.parts()) {
            all.within = Within::Parts(parts);
        }
        all
    }
}

impl<'h> Domain for Ahead<'h, '_> {
    type Of = Said<'h>;
    const NOTHING: Said<'h> = Said::NOTHING;

    #[inline]
    fn either(&self, one: Said<'h>, other: Said<'h>) -> Said<'h> {
        // The most of them by far: nothing was known up to now.
        if one.kinds == KindSet::EMPTY && matches!(one.within, Within::Nothing) {
            return other;
        }
        if let Within::Parts(of_one) = one.within
            && let Within::Parts(of_other) = other.within
            && of_one != of_other
        {
            return self.either_record(one, other);
        }
        one.or(other)
    }

    fn node(&self, flow: &Flow<'_>, of: &[Said<'h>], at: At) -> Said<'h> {
        let form = flow.form;
        // Where a part of a `match` reads its value, more is known of it.
        let in_part = |said: Said<'h>| {
            let Some(matches) = &form.matches else {
                return said;
            };
            match matches.in_part.get(&at) {
                Some(of) => self.in_part(&matches.all, *of, said),
                None => said,
            }
        };
        let said = |at: &At| of[*at as usize];
        match &form.nodes[at as usize] {
            Node::Constant(value) => Said::written(value),
            Node::Slot(slot) => match flow.name(at, *slot) {
                Some(name) => in_part(of[name as usize]),
                None => Said::ANY,
            },
            Node::FileLet { form: file, number } => match self.file(*file) {
                OfFile::Own => of[form.lets[*number as usize].1.value as usize],
                OfFile::Used(earlier) => earlier.lets[*number as usize],
                OfFile::Unread => Said::ANY,
            },
            Node::Fact { fact, .. } => self.fact(*fact),
            // It fails, and gives nothing.
            Node::Unbuilt(what) if *what == NO_PART => Said::NOTHING,
            // An earlier form of the file may have written what is kept.
            Node::Kept { .. } | Node::Unbuilt(_) => Said::ANY,
            Node::Index { base, key } => {
                in_part(said(base).part(said(key), written_text(form, *key), self.shapes))
            }
            // The second value stands in the place of `none`.
            Node::Default { first, second, .. } | Node::Or { first, second } => {
                self.either(said(first).without_none(), said(second))
            }
            Node::And { first, second } => self.either(said(first), said(second)),
            Node::If {
                then, otherwise, ..
            } => self.either(said(then), said(otherwise)),
            Node::Let { then, .. } => said(then),
            Node::Not { .. }
            | Node::Equal { .. }
            | Node::Order { .. }
            | Node::In { .. }
            | Node::Starts { .. }
            | Node::Stars { .. }
            | Node::StarsOf { .. }
            | Node::Matches { .. } => Said::of(BOOL),
            Node::Arithmetic {
                operator,
                left,
                right,
            } => self.arithmetic(*operator, said(left), said(right)),
            Node::Negative(value) => Said::of(said(value).kinds.and(NEGATIVE)),
            Node::List(elements) => {
                let all = elements.iter().map(|at| &of[*at as usize]);
                let have_parts = |one: &Said<'_>| !matches!(one.within, Within::Nothing);
                if all.clone().any(have_parts) {
                    let either = |all, one| self.either(all, one);
                    Said::list_of(all.copied().fold(Said::NOTHING, either))
                } else {
                    Said::list(all.fold(KindSet::EMPTY, |kinds, one| kinds.with(one.kinds)))
                }
            }
            Node::Record(_) => Said::of(RECORD),
            Node::TextWith(_) => Said::of(TEXT),
            Node::Search { quantity, list, .. } => match quantity {
                Quantity::Any | Quantity::All => Said::of(BOOL),
                Quantity::Count => Said::of(INT),
                Quantity::First => said(list).element(self.shapes),
            },
            Node::Build { key: Some(_), .. } => Said::of(RECORD),
            Node::Build { value, .. } => Said::list_of(said(value)),
            Node::Call { function, args, .. } => {
                let (kinds, elements) = given_by_functions()[*function as usize];
                let first = args.first().map_or(Said::NOTHING, said);
                match elements {
                    Elements::Of(elements) => Said {
                        kinds,
                        ..Said::list(elements)
                    },
                    Elements::One => first.element(self.shapes),
                    Elements::Json => self.shapes.of_json(),
                    Elements::OneOf => {
                        let kinds: Vec<KindSet> = args.iter().map(|at| said(at).kinds).collect();
                        Said::of(in_common(&kinds))
                    }
                    Elements::Parts => Said::list(first.kinds.and(TEXT.with(BYTES))),
                    Elements::BySep => {
                        let sep = args.get(1).map_or(NONE, |sep| said(sep).kinds);
                        let mut gives = KindSet::EMPTY;
                        if sep.meets(NONE.with(TEXT)) {
                            gives = TEXT;
                        }
                        Said::of(gives.with(sep.and(BYTES)))
                    }
                    // A part of a text is a text, and a part of a list a list.
                    Elements::Same => Said {
                        kinds: first.kinds.and(kinds),
                        within: first.within,
                    },
                    Elements::Unknown => Said::of(kinds),
                }
            }
            Node::CallFile {
                form: file,
                function,
                ..
            } => match self.file(*file) {
                OfFile::Own => of[flow.function(*function) as usize],
                OfFile::Used(earlier) => earlier.functions[*function as usize],
                OfFile::Unread => Said::ANY,
            },
            Node::Read { record, .. } => self.shapes.record(&form.records[*record as usize]),
            Node::Pattern { which, .. } => match which {
                PatternUse::Find => Said::of(RECORD),
                PatternUse::All => Said::list(RECORD),
                PatternUse::Replace => Said::of(TEXT),
            },
        }
    }

    fn write(&self, flow: &Flow<'_>, of: &[Said<'h>], write: Write<'_>) -> Said<'h> {
        match write {
            Write::Value(value) => of[value as usize],
            Write::Element(list) | Write::Handed(list) => of[list as usize].element(self.shapes),
            Write::Stream(fact) => self.fact(fact),
            Write::Param(param) => {
                let schema = param.schema.as_ref();
                let kinds = schema.map_or(KindSet::ANY, |schema| kinds_of(schema.kinds));
                if let Some(reads) = &param.reads {
                    return Said {
                        kinds,
                        ..self.shapes.read(reads)
                    };
                }
                match schema.and_then(|schema| schema.items.as_deref()) {
                    Some(items) => Said {
                        kinds,
                        ..Said::list(kinds_of(items.kinds))
                    },
                    None => Said::of(kinds),
                }
            }
            Write::Add { held, value } => {
                self.arithmetic(Operator::Add, of[held as usize], of[value as usize])
            }
            // The name stays the list or the record that it was, with other parts.
            Write::Inside => Said::of(KindSet::EMPTY),
            Write::Gave(call) => self.gave(flow, of, call),
            Write::Failed => Said::of(RECORD),
            Write::End => Said {
                kinds: NONE,
                within: Within::Nothing,
            },
            Write::Any => Said::ANY,
        }
    }
}

/// What `-` before a value takes.
const NEGATIVE: KindSet = NUMBER.with(DURATION);

/// The text of a node that is one that is written: the name of a field.
fn written_text(form: &Form, at: At) -> Option<&str> {
    match &form.nodes[at as usize] {
        Node::Constant(Value::Text(text)) => Some(text.as_str()),
        _ => None,
    }
}

/// Works out the kinds of a file that has no other error, by its flow, and tells of each use that
/// cannot go well. `earlier` is what the files that it uses give, by the numbers of
/// their forms, which `forms` has. What the file itself gives comes with the findings, and
/// with that what tells the records of its `match`es apart. `source` is the text of the file,
/// of which a fix is made.
pub(crate) fn look<'h>(
    flow: &Flow<'_>,
    host: &'h Host,
    forms: &[Form],
    earlier: &[Gives<'h>],
    shapes: &Shapes,
    source: &str,
    found: Vec<Found>,
) -> (Vec<Found>, Gives<'h>, Vec<Told>) {
    let form = flow.form;
    let fact = |name: &str| match host.fact(name) {
        Mounted::Here(fact) => Some(fact),
        _ => None,
    };
    let action = |name: &str| match host.action(name) {
        Mounted::Here(action) => Some(action),
        _ => None,
    };
    let ahead = Ahead {
        host: Some(host),
        own: forms.len() as u32,
        earlier,
        shapes,
        records: &form.records,
        matches: RefCell::default(),
        facts: form.facts.iter().map(|name| fact(name)).collect(),
        actions: form
            .pack_actions
            .iter()
            .map(|of| action(&of.name))
            .collect(),
    };
    let of = flow.work_out(&ahead);
    let mut look = Look {
        ahead: &ahead,
        flow,
        of: &of,
        form,
        forms,
        source,
        first: OnceCell::new(),
        once: OnceCell::new(),
        origins: OnceCell::new(),
        never: never_equal::Left::default(),
        near: NEAR_WORK,
        signs: OnceCell::new(),
        unfit: HashMap::default(),
        told: HashSet::default(),
        untyped: Untyped::default(),
        found: Kept::of(found),
    };
    look.file();
    let told = match &form.matches {
        Some(matches) => look.matches(&matches.all),
        None => Vec::new(),
    };
    let found = look.found.in_order();
    let gives = Gives {
        lets: form
            .lets
            .iter()
            .map(|(_, row)| of[row.value as usize])
            .collect(),
        functions: (0..form.functions.len() as u32)
            .map(|at| of[flow.function(at) as usize])
            .collect(),
        actions: (0..form.actions.len() as u32)
            .map(|at| of[flow.action(at) as usize])
            .collect(),
    };
    (found, gives, told)
}

/// The kinds that the `let`s, the functions and the actions of a file may give, each by
/// its number in the form.
pub(crate) struct GivenKinds {
    pub(crate) lets: Vec<KindSet>,
    pub(crate) functions: Vec<KindSet>,
    pub(crate) actions: Vec<KindSet>,
}

/// What the last of the files gives, worked out as when the files were loaded: each file
/// stands after those that it uses.
pub(crate) fn given(forms: &[Form], host: &Host) -> GivenKinds {
    let mut gives: Vec<Gives<'_>> = Vec::with_capacity(forms.len());
    let shapes = Shapes::default();
    for (at, form) in forms.iter().enumerate() {
        let (_, own, _) = look(
            &Flow::of(form),
            host,
            &forms[..at],
            &gives,
            &shapes,
            "",
            Vec::new(),
        );
        gives.push(own);
    }
    let own = gives.pop().unwrap_or_default();
    let kinds = |said: Vec<Said<'_>>| said.into_iter().map(|said| said.kinds).collect();
    GivenKinds {
        lets: kinds(own.lets),
        functions: kinds(own.functions),
        actions: kinds(own.actions),
    }
}

/// The kinds that each value of a file may have, with the word of no pack taken and
/// nothing known of the files that it uses: a value of any other kind is a fault of this
/// part, whatever a host gives. The reference holds what it computes against them where
/// a build checks itself.
pub(crate) fn of_nodes(form: &Form, own: u32) -> Vec<KindSet> {
    let shapes = Shapes::default();
    let ahead = Ahead {
        host: None,
        own,
        earlier: &[],
        shapes: &shapes,
        records: &form.records,
        matches: RefCell::default(),
        facts: vec![None; form.facts.len()],
        actions: vec![None; form.pack_actions.len()],
    };
    let of = Flow::of(form).work_out(&ahead);
    of[..form.nodes.len()]
        .iter()
        .map(|said| said.kinds)
        .collect()
}

/// An element that a list has for certain and that is of no kind that is taken: its
/// kinds, and where it is written.
type Unfit = (KindSet, Span);

struct Look<'l, 'h, 'e> {
    ahead: &'l Ahead<'h, 'e>,
    flow: &'l Flow<'l>,
    of: &'l [Said<'h>],
    form: &'l Form,
    forms: &'l [Form],
    source: &'l str,
    /// The first writing of each name that says a kind, by the name: made for the first
    /// finding that asks for one.
    first: OnceCell<HashMap<Var, u32>>,
    /// For each name of a run that is given a value once, the node of that value.
    once: OnceCell<HashMap<Var, At>>,
    /// Where the names of the file come from: made for the first comparison with a value
    /// that is written.
    origins: OnceCell<never_equal::Origins>,
    never: never_equal::Left,
    /// The work that is left for the fields that are nearest to one that is not declared.
    near: u64,
    /// Whether the file may have a signature.
    signs: OnceCell<bool>,
    /// The first element of a written list that is of no kind of a set, by the list and
    /// the set: many uses may name one long list.
    unfit: HashMap<(At, KindSet), Option<Unfit>>,
    /// Where something was told already: the condition of a rule with `held` or `every`
    /// is computed in several places, and stands in the text once.
    told: HashSet<(Span, String)>,
    /// What is given for the parameters of the file's actions that name no type.
    untyped: Untyped,
    found: Kept,
}

impl<'h> Look<'_, 'h, '_> {
    fn file(&mut self) {
        for at in 0..self.form.nodes.len() as At {
            if self.found.full() {
                return;
            }
            if self.flow.is_used(at) {
                self.node(at);
            }
        }
        for block in 0..self.form.blocks.len() as BlockAt {
            if self.found.full() {
                return;
            }
            if self.flow.has(block) {
                self.block(block);
            }
        }
        let form = self.form;
        let functions = form.functions.iter().map(|of| (&of.name, &of.params));
        let actions = form.actions.iter().map(|of| (&of.name, &of.params));
        for (name, params) in functions.chain(actions) {
            for param in params {
                if let Some(default) = &param.default {
                    self.param(default.value, param, name, true);
                }
            }
        }
        for asked in &form.answered {
            let words = format!("the answer `{}`", asked.answer);
            let of = Spot::Said {
                words: &words,
                name: &asked.answer,
            };
            let what = Spot::Of(&asked.param, &of);
            self.typed(asked.at, asked.kinds, &what, None);
            self.elements_of(asked.at, asked.items, &what);
        }
        for told in std::mem::take(&mut self.untyped).told(self.source) {
            self.found.keep(told);
        }
        self.left_out();
        self.held();
    }

    fn kinds(&self, at: At) -> KindSet {
        self.of[at as usize].kinds
    }

    /// What is known of an element of a value.
    fn element(&self, at: At) -> Said<'h> {
        self.of[at as usize].element(self.ahead.shapes)
    }

    /// Whether a use of a value may go well: it may have a kind that is taken, or
    /// nothing gives it a value, or it may only be `none`.
    fn may(&self, at: At, takes: KindSet) -> bool {
        let kinds = self.kinds(at);
        kinds.meets(takes) || kinds.without(NONE) == KindSet::EMPTY
    }

    fn tell(&mut self, code: Code, span: Span, message: String, hint: Option<String>) {
        let found = Found::error(code, span, message);
        self.tell_once(match hint {
            Some(hint) => found.hint(hint),
            None => found,
        });
    }

    /// The same with the parts of what it is about.
    fn tell_of(&mut self, found: Found, hint: Option<String>, about: About) {
        let found = found.about(about);
        self.tell_once(match hint {
            Some(hint) => found.hint(hint),
            None => found,
        });
    }

    fn tell_once(&mut self, found: Found) {
        if self.told.insert((found.span, found.message.clone())) {
            self.found.keep(found);
        }
    }

    fn span(&self, at: At) -> Span {
        self.form.spans[at as usize]
    }

    fn line(&self, span: Span) -> usize {
        let starts = &self.form.line_starts;
        starts
            .partition_point(|&begins| begins <= span.start)
            .max(1)
    }

    /// The line from which the kind of a value is known, where that is another line than
    /// the one that the value stands on.
    fn known_at(&self, at: At) -> Option<usize> {
        /// How many names in a row are followed.
        const MOST: usize = 32;
        let used = self.line(self.span(at));
        let mut at = at;
        let mut span = None;
        for _ in 0..MOST {
            match &self.form.nodes[at as usize] {
                Node::Slot(slot) => {
                    let name = self.flow.name(at, *slot)?;
                    let written = self.flow.written[*self.first().get(&name)? as usize];
                    match written.write {
                        Write::Value(value) => at = value,
                        Write::Param(_) | Write::Any | Write::End | Write::Inside => return None,
                        _ => {
                            span = written.span;
                            break;
                        }
                    }
                }
                Node::FileLet { form, number } => {
                    if *form != self.ahead.own {
                        return None;
                    }
                    at = self.form.lets.get(*number as usize)?.1.value;
                }
                _ => break,
            }
            span = Some(self.span(at));
        }
        span.map(|span| self.line(span))
            .filter(|line| *line != used)
    }

    fn first(&self) -> &HashMap<Var, u32> {
        self.first.get_or_init(|| {
            let mut first = HashMap::default();
            for (at, written) in self.flow.written.iter().enumerate() {
                let said = self.ahead.write(self.flow, self.of, written.write);
                if said.kinds.without(NONE) != KindSet::EMPTY {
                    first.entry(written.to).or_insert(at as u32);
                }
            }
            first
        })
    }

    fn once(&self) -> &HashMap<Var, At> {
        self.once.get_or_init(|| {
            let (mut once, mut met) = (HashMap::default(), HashSet::default());
            for written in &self.flow.written {
                if !met.insert(written.to) {
                    once.remove(&written.to);
                } else if let Write::Value(value) = written.write {
                    once.insert(written.to, value);
                }
            }
            once
        })
    }

    /// An element of the list at `at` that it has for certain and that is of no kind of
    /// `takes`: one that is written in it, where the list is written there, on a side of
    /// `+`, behind a function that keeps each of its elements, or where the only value of
    /// its name is given. `unique` may leave one out. The first is given, as they stand in
    /// the text.
    fn unfit(&mut self, at: At, takes: KindSet) -> Option<Unfit> {
        /// How many names, sums and calls are gone through.
        const MOST: usize = 64;
        let form = self.form;
        let mut open = vec![at];
        for _ in 0..MOST {
            let at = open.pop()?;
            match &form.nodes[at as usize] {
                Node::Slot(slot) => {
                    let value = (self.flow.name(at, *slot)).and_then(|name| self.once().get(&name));
                    open.extend(value);
                }
                Node::FileLet { form: file, number } if *file == self.ahead.own => {
                    let of = form.lets.get(*number as usize);
                    open.extend(of.map(|(_, row)| row.value));
                }
                // The left side is looked at first.
                Node::Arithmetic {
                    operator: Operator::Add,
                    left,
                    right,
                } => open.extend([*right, *left]),
                Node::Call { function, args, .. }
                    if matches!(
                        FUNCTIONS[*function as usize].name,
                        "sort" | "reverse" | "random.order"
                    ) =>
                {
                    open.extend(args.first());
                }
                Node::Constant(Value::List(_)) | Node::List(_) => {
                    let found = match self.unfit.get(&(at, takes)) {
                        Some(found) => *found,
                        None => {
                            let found = self.unfit_in(at, takes);
                            self.unfit.insert((at, takes), found);
                            found
                        }
                    };
                    if found.is_some() {
                        return found;
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// The first element of a list that is written at `at` that is of no kind of
    /// `takes`. One that may be `none` alone is passed, as everywhere.
    fn unfit_in(&self, at: At, takes: KindSet) -> Option<Unfit> {
        let unfit = |kinds: KindSet, span: Span| {
            let kinds = kinds.without(NONE);
            (kinds != KindSet::EMPTY && !kinds.meets(takes)).then_some((kinds, span))
        };
        match &self.form.nodes[at as usize] {
            Node::List(elements) => elements
                .iter()
                .find_map(|at| unfit(self.kinds(*at), self.span(*at))),
            Node::Constant(Value::List(elements)) => elements
                .iter()
                .find_map(|one| unfit(KindSet::one(one.kind()), self.span(at))),
            _ => None,
        }
    }

    /// The elements of a list, where they are held to `takes`. `what` gives the
    /// words that say so, where one is not, and `of` names the list.
    fn elements(
        &mut self,
        at: At,
        takes: KindSet,
        what: &dyn Fn() -> String,
        of: &Spot<'_>,
        all: Option<&str>,
    ) {
        let element = Spot::Element(of);
        // A list of which every element that it may have is of a kind that is not
        // taken. An empty one has none.
        let kinds = self.element(at).kinds.without(NONE);
        if kinds != KindSet::EMPTY && !kinds.meets(takes) {
            let message = format!("{}, and one of this list is {kinds}", what());
            return self.tell_of(
                Found::error(Code::BadArguments, self.span(at), message),
                all.map(str::to_owned),
                element.takes(takes, kinds),
            );
        }
        let Some((kinds, span)) = self.unfit(at, takes) else {
            return;
        };
        let line = self.line(span);
        let from = if line == self.line(self.span(at)) {
            String::new()
        } else {
            format!(" (from line {line})")
        };
        let hint = if kinds.meets(SHOWN) {
            (takes.has(Kind::Text)).then_some("`text(x)` gives it as a text")
        } else {
            (kinds == LIST).then_some("`xs + ys` gives the elements of two lists as one list")
        };
        let message = format!("{}, and one of this list is {kinds}{from}", what());
        self.tell_of(
            Found::error(Code::BadArguments, self.span(at), message),
            hint.map(str::to_owned),
            element.takes(takes, kinds),
        );
    }

    /// The kinds of a value as they are said. A pack's `string` may hold a time as well,
    /// and where that is no matter it is called what its pack calls it, a text.
    fn said(&self, at: At) -> KindSet {
        let Said { kinds, within } = self.of[at as usize];
        let kinds = kinds.without(NONE);
        match within {
            Within::Of(schema) if kinds.has(Kind::Text) && !schema.is_time() => kinds.without(TIME),
            _ => kinds,
        }
    }

    /// What a value is, as a message says it: `an int`, and `an int (from line 3)`.
    fn shown(&self, at: At) -> String {
        let kinds = self.said(at);
        match self.known_at(at) {
            Some(line) => format!("{kinds} (from line {line})"),
            None => kinds.to_string(),
        }
    }

    /// A value where the language takes some kinds alone. `takes` says so in a sentence.
    fn alone(&mut self, at: At, kinds: KindSet, takes: &str) {
        if self.may(at, kinds) {
            return;
        }
        let message = format!("{takes}, and this is {}", self.shown(at));
        let is = self.said(at);
        let hint = if kinds == DURATION {
            Some("a duration is written with its unit, as `5s`, `200ms` or `2m`")
        } else if kinds == LIST && is == RECORD {
            Some("`entries(r)` gives the fields of a record as a list of `{key, value}`")
        } else if kinds == LIST && is == TEXT {
            Some("`lines(t)` and `split(t)` give the parts of a text as a list")
        } else if kinds == LIST && is == BYTES {
            Some("`bytes.list(b)` gives the bytes as a list of ints from 0 to 255")
        } else {
            None
        };
        self.tell_of(
            Found::error(Code::BadKind, self.span(at), message),
            hint.map(str::to_owned),
            About::kinds(kinds, is),
        );
    }

    /// Two values where some kinds are taken together. The finding stands at `span`.
    fn pair(&mut self, does: Pairs, left: At, right: At, span: Span) {
        if does.takes(self.kinds(left), self.kinds(right)) {
            return;
        }
        let message = does.refuses(&self.shown(left), &self.shown(right));
        let (one, other) = (self.said(left), self.said(right));
        let hint = match does {
            Pairs::Arithmetic(Operator::Add) if one == BYTES || other == BYTES => Some(
                "`utf8.encode(t)` gives the bytes of a text, and `utf8.decode(b)` the text of bytes",
            ),
            Pairs::Arithmetic(Operator::Add) if one == TEXT || other == TEXT => Some(
                "`f\"…{VALUE}…\"` writes a value into a text, and `int(t)` reads a number from one",
            ),
            Pairs::In if other == BYTES && one == INT => {
                Some("one byte is sought as bytes: `x\"0a\" in b`")
            }
            Pairs::In if other == BYTES => Some("`utf8.encode(t)` gives the bytes of a text"),
            Pairs::Order if one == BYTES && other == BYTES => Some(
                "bytes have no order; `bytes.int(b, \"big\")` gives the number that 1 to 8 of them are",
            ),
            Pairs::Part
                if matches!(
                    written_text(self.form, right),
                    Some("length" | "len" | "size" | "count")
                ) =>
            {
                Some("`len(x)` gives how many characters, elements or fields a value has")
            }
            _ => None,
        };
        self.tell(Code::BadKind, span, message, hint.map(str::to_owned));
    }

    /// A value for a parameter that a type of JSON Schema describes. `what` names it.
    fn typed(&mut self, at: At, takes: Kinds, what: &Spot<'_>, hint: Option<String>) {
        if self.may(at, kinds_of(takes)) {
            return;
        }
        let message = format!(
            "{what} takes {}, and this is {}",
            taken(takes),
            self.shown(at)
        );
        let about = what.takes(kinds_taken(takes), self.said(at));
        let found = Found::error(Code::BadArguments, self.span(at), message);
        self.tell_of(found, hint, about);
    }

    /// A value for a parameter of a head of the file `name`, or of one that it uses.
    /// `here` says that it is one of the file.
    fn param(&mut self, at: At, param: &Param, name: &str, here: bool) {
        let Some(schema) = &param.schema else { return };
        let word = param.name.as_str();
        // A parameter of an action that names no type is a text, and the head says so
        // nowhere: the finding says how it names one.
        let kinds = self.said(at);
        let mut one = kinds.kinds();
        let typed = match (one.next(), one.next()) {
            (Some(kind), None) => Some(kind.as_str()),
            _ => None,
        };
        let hint = typed.filter(|_| param.untyped).map(|typed| {
            format!(
                "a parameter of an action that names no type is a text: `{word}: {typed}` in the head of `{name}` takes {kinds}"
            )
        });
        let of = Spot::Named(name);
        let what = Spot::Of(word, &of);
        let before = self.found.len();
        self.typed(at, schema.kinds, &what, hint);
        if here && param.untyped {
            self.without_a_type(at, param.at, before);
        }
        self.elements_of(at, items_of(schema), &what);
        if let Some(reads) = &param.reads
            && self.found.len() == before
        {
            // One that may be left out takes `none`, which its type does not read.
            let or_none = schema.kinds.has(Kinds::NULL);
            self.reads(at, reads, or_none, &what, &mut Vec::new());
        }
    }

    /// A value that is given for a parameter of the file without a type, for which what
    /// was found after there were `before` is told. It waits for what the others give.
    fn without_a_type(&mut self, at: At, name: Span, before: usize) {
        let kinds = self.kinds(at).without(NONE);
        let mut kinds = kinds.kinds();
        let one = kinds.next().filter(|_| kinds.next().is_none());
        if self.found.len() > before {
            for found in self.found.take_after(before) {
                self.untyped.refused(name, one, found);
            }
        } else if one.is_some() {
            // One that may be of several kinds says nothing of the type.
            self.untyped.given(name, one);
        }
    }

    /// The elements of a list for a parameter that has a type for them.
    fn elements_of(&mut self, at: At, items: Option<Kinds>, of: &Spot<'_>) {
        let Some(items) = items else { return };
        let takes = kinds_of(items);
        let what = || format!("{} takes {}", Spot::Element(of), taken(items));
        let all = "`[text(x) for x in xs]` gives the elements as texts";
        let all = takes.has(Kind::Text).then_some(all);
        self.elements(at, takes, &what, of, all);
    }

    /// The arguments of a fact, in the order of its parameters.
    fn of_fact(&mut self, fact: u32, args: &[At]) {
        let Some(fact) = self.ahead.facts[fact as usize] else {
            return;
        };
        let params = fact.params.iter().flat_map(|params| &params.properties);
        for ((name, schema), at) in params.zip(args) {
            // One that may be left out and is stands here as `none`.
            let of = Spot::Named(&fact.name);
            let what = Spot::Of(name, &of);
            self.typed(*at, schema.kinds, &what, None);
            self.elements_of(*at, items_of(schema), &what);
        }
    }

    fn node(&mut self, at: At) {
        let form = self.form;
        // Of the tests of a `match` it is told as of its parts.
        if let Some(matches) = &form.matches
            && matches.nodes.contains(&at)
        {
            return;
        }
        let span = self.span(at);
        match &form.nodes[at as usize] {
            Node::Index { base, key } => {
                self.pair(Pairs::Part, *base, *key, span);
                self.declared_field(*base, *key);
            }
            Node::Order { left, right, .. } => self.pair(Pairs::Order, *left, *right, span),
            Node::In {
                left,
                right,
                negated,
            } => {
                self.pair(Pairs::In, *left, *right, span);
                self.within(*left, *right, *negated);
            }
            Node::Equal {
                left,
                right,
                negated,
            } => self.equal(*left, *right, *negated),
            Node::Starts {
                left,
                right,
                at_end,
            } => {
                let does = if *at_end { Pairs::Ends } else { Pairs::Starts };
                self.pair(does, *left, *right, span);
                self.signature(*left, *right, if *at_end { "ends" } else { "starts" });
            }
            Node::Arithmetic {
                operator,
                left,
                right,
            } => self.pair(Pairs::Arithmetic(*operator), *left, *right, span),
            Node::Stars { left, .. } | Node::Matches { left, .. } => {
                self.alone(*left, TEXT, "`matches` takes a text on its left");
            }
            Node::StarsOf { left, right } => {
                self.alone(*left, TEXT, "`matches` takes a text on its left");
                let takes = "`matches` takes a text with stars or a pattern on its right";
                self.alone(*right, TEXT, takes);
            }
            Node::Negative(value) => {
                let takes = "`-` before a value takes a number or a duration";
                self.alone(*value, NEGATIVE, takes);
            }
            Node::TextWith(parts) => {
                for part in parts {
                    if let Part::Value(value) = part {
                        self.in_text(*value);
                    }
                }
            }
            Node::Record(fields) => {
                for (key, _) in fields {
                    if let FieldKey::Computed(key) = key {
                        self.key(*key);
                    }
                }
            }
            Node::Search { list, .. } => self.list(*list, WHATS[1]),
            Node::Build {
                key, list, take, ..
            } => {
                let what = if key.is_some() { WHATS[5] } else { WHATS[2] };
                self.list(*list, what);
                self.take(*take);
                if let Some(key) = key {
                    self.key(*key);
                }
            }
            Node::Call { function, args, .. } => {
                let function = &FUNCTIONS[*function as usize];
                if self.two_for_one_list(at, function, args) {
                    return;
                }
                self.with_more(function, args);
                let kinds_at = |at: usize| args.get(at).map_or(NONE, |arg| self.kinds(*arg));
                if let Some((place, takes, what)) = elements_of(function, kinds_at)
                    && let (Some(list), Some(param)) = (args.get(place), function.params.get(place))
                {
                    let of = Spot::Named(function.name);
                    let what = || what.to_owned();
                    let parts = self.element(*list).kinds.without(NONE) == BYTES;
                    let hint = "`join(parts, x\"\")` puts bytes one after another";
                    let hint = (function.name == "join" && parts).then_some(hint);
                    self.elements(*list, takes, &what, &Spot::Of(param.name, &of), hint);
                }
                for (param, at) in function.params.iter().zip(args) {
                    self.of_language(*at, function.name, param);
                }
            }
            Node::Pattern {
                which,
                text,
                new,
                exactly,
                ..
            } => {
                let name = match which {
                    PatternUse::Find => "re.find",
                    PatternUse::All => "re.all",
                    PatternUse::Replace => "re.replace",
                };
                let function = FUNCTIONS.iter().find(|function| function.name == name);
                let params = function.map_or(&[][..], |function| function.params);
                let given = [
                    (Some(*text), params.first()),
                    (*new, params.get(2)),
                    (*exactly, params.get(3)),
                ];
                for (at, param) in given {
                    if let (Some(at), Some(param)) = (at, param) {
                        self.of_language(at, name, param);
                    }
                }
            }
            Node::Fact { fact, args } => self.of_fact(*fact, args),
            Node::CallFile {
                form: file,
                function,
                args,
            } => {
                let form = self.forms.get(*file as usize).unwrap_or(form);
                if let Some(function) = form.functions.get(*function as usize) {
                    for (param, at) in function.params.iter().zip(args) {
                        if let Some(at) = at {
                            self.param(*at, param, &function.name, false);
                        }
                    }
                }
            }
            Node::Constant(_)
            | Node::Slot(_)
            | Node::FileLet { .. }
            | Node::Kept { .. }
            | Node::Default { all: true, .. }
            | Node::And { .. }
            | Node::Or { .. }
            | Node::Not { .. }
            | Node::If { .. }
            | Node::List(_)
            | Node::Let { .. }
            | Node::Unbuilt(_) => {}
            Node::Default { first, second, .. } => self.never_none(*first, *second),
            Node::Read { record, value } => self.read(&form.records[*record as usize], *value),
        }
    }

    /// `min(a, b)`, whose second argument is a `by` that no value of its kind can be, or
    /// whose first is no list: the brackets of a list are what is missing.
    fn two_for_one_list(&mut self, at: At, function: &Function, args: &[At]) -> bool {
        let (&[list, by], Some(which)) = (args, function.of_one_list) else {
            return false;
        };
        if !self.form.has_unnamed(at) {
            return false;
        }
        let no_list = !self.may(list, LIST);
        if !no_list && self.may(by, function.params[1].kinds) {
            return false;
        }
        let span = self.span(list).to(self.span(by));
        self.tell_once(brackets_missing(
            (function, which),
            span,
            self.source,
            no_list,
        ));
        true
    }

    /// The value that `text` and `int` are given with a `base`, and `text` with `digits`
    /// or `whole`: they take fewer kinds then than without one, as the table of the
    /// functions says in words alone.
    fn with_more(&mut self, function: &Function, args: &[At]) {
        let name = function.name;
        let given = |at: At| self.kinds(at) == INT;
        let (value, with, takes) = match (name, args) {
            ("text", &[_, base, digits, _]) if given(base) && given(digits) => {
                let message = format!("`text` takes no `digits` with a `base`: {BASE_AND_DIGITS}");
                return self.tell(Code::BadArguments, self.span(digits), message, None);
            }
            ("text", &[value, base, ..]) if given(base) => (value, "a `base`", INT),
            ("text", &[value, _, digits, _]) if given(digits) => (value, "`digits`", NUMBER),
            ("text", &[value, .., whole]) if given(whole) => (value, "`whole`", NUMBER),
            ("int", &[value, base]) if given(base) => (value, "a `base`", TEXT),
            ("clamp", &[x, low, high]) => {
                if !self.no_order([("x", x), ("low", low), ("high", high)]) {
                    self.nothing_between(low, high);
                }
                return;
            }
            ("find", &[x, what, _]) => return self.found_in(x, what),
            _ => return,
        };
        // A value that the function never takes is told as it always is.
        if self.may(value, takes) || !self.may(value, function.params[0].kinds) {
            return;
        }
        let message = format!(
            "`{name}` with {with} takes {takes} as `x`, and this is {}",
            self.shown(value)
        );
        let about = Spot::Of("x", &Spot::Named(name)).takes(takes, self.said(value));
        let found = Found::error(Code::BadArguments, self.span(value), message);
        self.tell_of(found, None, about);
    }

    /// Whether a value is known to be a text or bytes, in which a part of its own kind is
    /// sought. A list and a record are asked for any value, and a time, which the `string` of
    /// a pack may hold, for none.
    fn has_parts(&self, at: At) -> bool {
        let kinds = self.said(at);
        kinds.meets(PARTED) && kinds.without(PARTED) == KindSet::EMPTY
    }

    /// `find`, whose `what` goes with its `x`: a text is a part of a text and bytes are one of
    /// bytes, while a list has any value.
    fn found_in(&mut self, x: At, what: At) {
        let of = self.said(x);
        if of == LIST {
            return self.sought_in_list(what, x);
        }
        // Of anything else than these two it is told as it always is.
        if !self.has_parts(x) || self.may(what, of) {
            return;
        }
        let message = format!(
            "`what` of `find` takes {of} where `x` is {of}, and this is {}",
            self.shown(what)
        );
        let given = self.said(what);
        let hint = match &self.form.nodes[what as usize] {
            Node::Constant(Value::Int(byte)) if of == BYTES => Some(match u8::try_from(*byte) {
                Ok(byte) => format!("one byte is sought as bytes: `x\"{byte:02x}\"`"),
                Err(_) => "a byte is from 0 to 255, and is sought as bytes: `x\"0a\"`".to_owned(),
            }),
            _ if of == BYTES && given == INT => {
                Some("`bytes.of([n])` is the one byte that a number stands for".to_owned())
            }
            _ if of == BYTES && given == TEXT => self
                .written_as_bytes(what)
                .or_else(|| Some("`utf8.encode(t)` gives the bytes of a text".to_owned())),
            _ if of == TEXT && given == BYTES => Some(TEXTS_OF_BYTES.to_owned()),
            _ if of == TEXT && given.without(SHOWN) == KindSet::EMPTY => {
                Some("`text(x)` writes a value as a text".to_owned())
            }
            _ => None,
        };
        let about = Spot::Of("what", &Spot::Named("find")).takes(of, given);
        let found = Found::error(Code::BadArguments, self.span(what), message);
        self.tell_of(found, hint, about);
    }

    /// Tells of the first two of what `clamp` is given that have no order with one another,
    /// whatever kinds they have in the run. An argument that has an order with nothing is
    /// told of by itself.
    fn no_order(&mut self, given: [(&'static str, At); 3]) -> bool {
        if !given.iter().all(|(_, at)| self.may(*at, ORDERED)) {
            return false;
        }
        for (one, with) in [(1, 0), (2, 0), (2, 1)] {
            let ((name, at), (other, beside)) = (given[one], given[with]);
            let (kinds, takes) = (self.kinds(at), with_every_number(self.kinds(beside)));
            // Of what nothing gives a value, and of what is only `none`, nothing is known.
            if !kinds.meets(ORDERED) || !takes.meets(ORDERED) || kinds.meets(takes.and(ORDERED)) {
                continue;
            }
            let message = format!(
                "`{name}` of `clamp` is {}, and `{other}` is {}, which have no order with one another",
                self.shown(at),
                self.shown(beside)
            );
            let about = Spot::Of(name, &Spot::Named("clamp")).takes(takes, self.said(at));
            let found = Found::error(Code::BadArguments, self.span(at), message);
            self.tell_of(found, None, about);
            return true;
        }
        false
    }

    /// `clamp` with a `low` above its `high`, where both are written.
    fn nothing_between(&mut self, low: At, high: At) {
        let (Some(least), Some(greatest)) = (self.written(low), self.written(high)) else {
            return;
        };
        if ops::compare(&least, &greatest) != Some(Ordering::Greater) {
            return;
        }
        // By their names the two may stand in any order.
        let (mut first, mut last) = (self.span(low), self.span(high));
        if last.start < first.start {
            (first, last) = (last, first);
        }
        let message = "`low` of `clamp` is above its `high`, so nothing lies between them";
        let found = Found::error(Code::BadArguments, first.to(last), message);
        self.tell_of(
            found,
            Some("`clamp(x, low, high)` has the lesser of the two first".to_owned()),
            Spot::Of("low", &Spot::Named("clamp")).about(),
        );
    }

    /// An argument of a function of the language. One that may be left out and is
    /// stands here as `none`.
    fn of_language(&mut self, at: At, name: &str, param: &crate::functions::Param) {
        if param.takes == Takes::Pattern || self.may(at, param.kinds) {
            return;
        }
        let takes = match param.takes {
            Takes::ValueOrFunction if param.name == "by" => {
                "the name of a field, as a text, or a function".to_owned()
            }
            Takes::ValueOrFunction => format!("{} or a function", param.kinds),
            _ => param.kinds.to_string(),
        };
        let message = format!(
            "`{}` of `{name}` takes {takes}, and this is {}",
            param.name,
            self.shown(at)
        );
        let hint = hint_of(name, param.name, param.kinds, self.said(at)).map(str::to_owned);
        let about = Spot::Of(param.name, &Spot::Named(name)).takes(param.kinds, self.said(at));
        let found = Found::error(Code::BadArguments, self.span(at), message);
        self.tell_of(found, hint, about);
    }

    /// A value in the braces of a text.
    fn in_text(&mut self, at: At) {
        if self.may(at, SHOWN) {
            return;
        }
        let message = format!(
            "a text with values takes none that is not written as text, and this is {}",
            self.shown(at)
        );
        let hint = if self.said(at) == BYTES {
            TEXTS_OF_BYTES
        } else {
            "`json.text(x)` writes a list or a record, and `join(xs, \", \")` the elements of a list"
        };
        let about = About::kinds(SHOWN, self.said(at));
        let found = Found::error(Code::BadKind, self.span(at), message);
        self.tell_of(found, Some(hint.to_owned()), about);
    }

    fn key(&mut self, at: At) {
        self.alone(at, TEXT, "a key in round brackets is a text");
    }

    fn list(&mut self, at: At, what: &str) {
        self.alone(at, LIST, &format!("{what} goes through a list"));
    }

    fn take(&mut self, take: Option<At>) {
        if let Some(take) = take {
            self.alone(take, INT, "`take` takes an int");
        }
    }

    fn block(&mut self, at: BlockAt) {
        let form = self.form;
        let block = &form.blocks[at as usize];
        for (step, span) in block.steps.iter().zip(&block.spans) {
            match step {
                Step::Wait(time) => self.alone(*time, DURATION, "`wait` takes a duration"),
                Step::WaitUntil { limit, .. } => {
                    self.alone(*limit, DURATION, "`up to` takes a duration");
                }
                Step::Fail(value) => {
                    let takes = "`fail` takes a text, or a record with `code` and `message`";
                    self.alone(*value, TEXT.with(RECORD), takes);
                }
                Step::For { list, take, .. } => {
                    self.list(*list, WHATS[0]);
                    self.take(*take);
                }
                Step::ForStream {
                    fact, args, take, ..
                } => {
                    self.of_fact(*fact, args);
                    self.take(*take);
                }
                Step::Set {
                    slot,
                    places,
                    add,
                    value,
                } => {
                    let Some(name) = self.flow.name_in(at, *slot) else {
                        continue;
                    };
                    self.set(self.of[name as usize], places, *add, *value, *span);
                }
                // What is kept may have any kind, and a place or a value that nothing takes
                // is one there as well.
                Step::Keep {
                    places, add, value, ..
                } => self.set(Said::ANY, places, *add, *value, *span),
                Step::Call(call) => self.call(call),
                // The reader takes a duration alone after `held` and `every`.
                Step::Every(_)
                | Step::Let { .. }
                | Step::If { .. }
                | Step::While { .. }
                | Step::Defer(_)
                | Step::Return(_)
                | Step::Stop
                | Step::Break
                | Step::Continue
                | Step::Free(_)
                | Step::Unbuilt(_) => {}
            }
        }
    }

    /// A `set` of a name with a value of `there`: each place against what is there, and
    /// with `+=` the two values.
    fn set(&mut self, mut there: Said<'h>, places: &[At], add: bool, value: At, span: Span) {
        for place in places {
            let key = self.of[*place as usize];
            if !Pairs::Put.takes(there.kinds, key.kinds) {
                let there = there.kinds.without(NONE).to_string();
                let message = Pairs::Put.refuses(&there, &self.shown(*place));
                self.tell(Code::BadKind, span, message, None);
                return;
            }
            there = there.part(key, written_text(self.form, *place), self.ahead.shapes);
        }
        let does = Pairs::Arithmetic(Operator::Add);
        if add && !does.takes(there.kinds, self.kinds(value)) {
            let there = there.kinds.without(NONE).to_string();
            let message = does.refuses(&there, &self.shown(value));
            self.tell(Code::BadKind, span, message, None);
        }
    }

    fn call(&mut self, call: &Call) {
        match &call.action {
            Callee::OfPack { action, args, .. } => {
                let Some(action) = self.ahead.actions[*action as usize] else {
                    return;
                };
                for (name, at) in args {
                    if let Some(schema) = action.params.property(name.as_str()) {
                        let of = Spot::Named(&action.name);
                        let what = Spot::Of(name.as_str(), &of);
                        let host = self
                            .ahead
                            .host
                            .filter(|_| !self.may(*at, kinds_of(schema.kinds)));
                        let hint = host.and_then(|host| {
                            host.takes_instead(action, name.as_str(), self.said(*at))
                        });
                        self.typed(*at, schema.kinds, &what, hint);
                        self.elements_of(*at, items_of(schema), &what);
                    }
                }
            }
            Callee::OfFile { form, action, args } => {
                let used = self.forms.get(*form as usize);
                let form = used.unwrap_or(self.form);
                if let Some(action) = form.actions.get(*action as usize) {
                    for (param, at) in action.params.iter().zip(args) {
                        if let Some(at) = at {
                            self.param(*at, param, &action.name, used.is_none());
                        }
                    }
                }
            }
        }
        if let Some(retry) = &call.retry {
            if let Tries::Value(times) = retry.times {
                self.alone(times, INT, "`retry` takes an int");
            }
            if let Some(wait) = retry.wait {
                self.alone(wait, DURATION, "`wait` after `retry` takes a duration");
            }
        }
        if let Some(each) = &call.each {
            self.list(each.list, WHATS[4]);
            self.take(each.take);
            if let Some(most) = each.most {
                let word = if each.apart { "parallel" } else { "concurrent" };
                self.alone(most, INT, &format!("`{word}` takes an int"));
            }
        }
    }
}

mod declared;
mod held;
mod left_out;
mod matches;
mod never_equal;

#[cfg(test)]
mod tests;

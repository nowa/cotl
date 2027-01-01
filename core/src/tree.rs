//! The tree: a file as its text has it, with where each part begins and ends.
//!
//! Nothing here is found or checked: a name is the words that were written, and a call
//! holds what stood after it. Only the reader's own parts see the tree. Chains of one
//! operator lie flat, so the tree is never deeper than values, steps and brackets stand
//! inside one another in the text, which the language holds to 64.

use std::borrow::Cow;
use std::ops::Deref;
use std::slice;

use crate::span::Span;
use crate::value::{Duration, Num};

/// A word that was written as a name.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Word {
    pub(crate) text: Box<str>,
    pub(crate) span: Span,
}

/// A name with its dots: `agent.state`, `path.name`. Which of its words are the name and
/// which are fields of its value is found later.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Name {
    pub(crate) words: Words,
}

/// The words of a name, one or more. Most names have one, which takes no room of its own.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Words {
    One(Word),
    Many(Box<[Word]>),
}

impl Deref for Words {
    type Target = [Word];

    fn deref(&self) -> &[Word] {
        match self {
            Self::One(word) => slice::from_ref(word),
            Self::Many(words) => words,
        }
    }
}

impl Name {
    #[inline]
    pub(crate) fn span(&self) -> Span {
        match (self.words.first(), self.words.last()) {
            (Some(first), Some(last)) => first.span.to(last.span),
            _ => Span::default(),
        }
    }

    /// The name as it is written, with its dots.
    pub(crate) fn text(&self) -> Cow<'_, str> {
        let words = match &self.words {
            Words::One(word) => return Cow::Borrowed(&word.text),
            Words::Many(words) => words,
        };
        let bytes = words.iter().map(|word| word.text.len() + 1).sum();
        let mut whole = String::with_capacity(bytes);
        for word in words {
            whole.push_str(&word.text);
            whole.push('.');
        }
        whole.pop();
        Cow::Owned(whole)
    }
}

#[derive(Debug, PartialEq)]
pub(crate) struct File {
    pub(crate) items: Vec<Item>,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Item {
    pub(crate) kind: ItemKind,
    pub(crate) span: Span,
    /// The comment lines directly above it, each without its `#`.
    pub(crate) comment: Vec<Span>,
}

/// `only [ … ]` after a `use`: the facts and the actions of the place that the file
/// reaches through the other.
#[derive(Debug, PartialEq)]
pub(crate) struct Only {
    /// Where the list stands, with its brackets.
    pub(crate) span: Span,
    /// Its elements, each a name or a beginning with `*` after it, and where it stands.
    pub(crate) names: Vec<(Box<str>, Span)>,
}

#[derive(Debug, PartialEq)]
pub(crate) enum ItemKind {
    /// The line by which a file says its place.
    Place(PlaceLine),
    Use {
        path: Box<str>,
        path_span: Span,
        name: Word,
        only: Option<Only>,
    },
    Let {
        name: Word,
        value: Value,
    },
    Function(Function),
    Keep {
        name: Word,
        value: Value,
    },
    /// `record NAME { … }`, which says the fields of a record.
    Record(Declared),
    Action(Action),
    Rule(Rule),
    /// In a box: with its four values it is larger than every other item, and each item of a
    /// file takes the room of the largest.
    Example(Box<Example>),
}

/// `place NAME` or `place "PATH"`, with the packs and the lines that stand after it.
#[derive(Debug, PartialEq)]
pub(crate) struct PlaceLine {
    pub(crate) place: PlaceOf,
    /// The files of packs, each with where its path stands.
    pub(crate) packs: Vec<(Box<str>, Span)>,
    /// The name of the events that the lines of a source are.
    pub(crate) lines: Option<Name>,
}

/// What a file names as its place.
#[derive(Debug, PartialEq)]
pub(crate) enum PlaceOf {
    /// A place by its name.
    Name(Word),
    /// The file of a place, and where its path stands.
    File(Box<str>, Span),
}

#[derive(Debug, PartialEq)]
pub(crate) struct Function {
    pub(crate) name: Word,
    pub(crate) params: Vec<Param>,
    pub(crate) body: FunctionBody,
}

#[derive(Debug, PartialEq)]
pub(crate) enum FunctionBody {
    Value(Body),
    Steps(Block),
}

#[derive(Debug, PartialEq)]
pub(crate) struct Action {
    pub(crate) name: Word,
    pub(crate) params: Vec<Param>,
    pub(crate) block: Block,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Param {
    pub(crate) name: Word,
    pub(crate) kind: Option<(Type, Span)>,
    /// The value after `=`, with which the parameter may be left out.
    pub(crate) default: Option<Value>,
}

/// A record that the file declares.
#[derive(Debug, PartialEq)]
pub(crate) struct Declared {
    pub(crate) name: Word,
    pub(crate) of: DeclaredOf,
}

/// What a record is declared as.
#[derive(Debug, PartialEq)]
pub(crate) enum DeclaredOf {
    /// These fields, from its `{` to its `}`.
    Fields(Span, Vec<Member>),
    /// One of several: the names of declared records, with `|` between them.
    Several(Vec<Name>),
    /// A list that is read as a whole: the type `[TYPE]`, and where it stands.
    List(Type, Span),
}

impl Declared {
    /// Its fields. One of several has none of its own, and a list has none.
    pub(crate) fn fields(&self) -> &[Member] {
        match &self.of {
            DeclaredOf::Fields(_, fields) => fields,
            DeclaredOf::Several(_) | DeclaredOf::List(..) => &[],
        }
    }

    /// The names of the records of which it is one.
    pub(crate) fn several(&self) -> &[Name] {
        match &self.of {
            DeclaredOf::Fields(..) | DeclaredOf::List(..) => &[],
            DeclaredOf::Several(names) => names,
        }
    }

    /// The type of the list that it is, and where that stands.
    pub(crate) fn list(&self) -> Option<(&Type, Span)> {
        match &self.of {
            DeclaredOf::List(kind, span) => Some((kind, *span)),
            DeclaredOf::Fields(..) | DeclaredOf::Several(_) => None,
        }
    }
}

/// A field of a declared record.
#[derive(Debug, PartialEq)]
pub(crate) struct Member {
    /// Its name, which stands in quotes where it is no word.
    pub(crate) name: Word,
    pub(crate) kind: (Type, Span),
    /// The value after `=`, which is written out.
    pub(crate) default: Option<Value>,
    /// The comment lines directly above it, each without its `#`.
    pub(crate) comment: Vec<Span>,
}

/// The type that a parameter or a field is written with.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Type {
    /// Every value, `none` as well.
    Any,
    Text,
    Int,
    Num,
    Duration,
    Time,
    Bytes,
    Bool,
    List,
    /// A list whose elements are all texts.
    Words,
    Record,
    /// Texts with `|` between them.
    OneOf(Vec<Box<str>>),
    /// `[TYPE]`: a list whose elements each fit the type.
    ListOf(Box<(Type, Span)>),
    /// A record that the file declares, or behind the name of a used file one of that.
    Named(Box<Name>),
}

#[derive(Debug, PartialEq)]
pub(crate) struct Rule {
    pub(crate) triggers: Vec<Trigger>,
    pub(crate) modifiers: Vec<Modifier>,
    pub(crate) when: Option<Value>,
    pub(crate) then: Then,
}

/// An event that sets a rule off, and what it is asked for.
#[derive(Debug, PartialEq)]
pub(crate) struct Trigger {
    pub(crate) name: Name,
    pub(crate) asked: Option<Value>,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Modifier {
    pub(crate) kind: ModifierKind,
    pub(crate) span: Span,
}

#[derive(Debug, PartialEq)]
pub(crate) enum ModifierKind {
    Held(Value),
    Every(Value),
    Mode(Mode),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Single,
    Restart,
    Queue(Option<u32>),
    Parallel(Option<u32>),
}

#[derive(Debug, PartialEq)]
pub(crate) enum Then {
    Steps(Block),
    Value(Value),
}

#[derive(Debug, PartialEq)]
pub(crate) struct Example {
    pub(crate) value: Value,
    pub(crate) given: Option<Value>,
    /// What stands after `gives`, or after `fails`. Without it there is a `keeps`.
    pub(crate) wanted: Option<Value>,
    /// Whether it is `fails`: the failure that must come.
    pub(crate) fails: bool,
    /// What stands after `keeps`: the kept values as they must be after the run.
    pub(crate) keeps: Option<Value>,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Block {
    pub(crate) steps: Vec<Step>,
    pub(crate) span: Span,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Step {
    pub(crate) kind: StepKind,
    pub(crate) span: Span,
}

#[derive(Debug, PartialEq)]
pub(crate) enum StepKind {
    Call(Box<Call>),
    Let {
        name: Word,
        value: Value,
    },
    /// `set NAME = VALUE`, with the places after the name, and `+=` where `add` is set.
    Set {
        name: Word,
        places: Vec<Place>,
        add: bool,
        value: Value,
    },
    If {
        arms: Vec<(Value, Block)>,
        otherwise: Option<Block>,
    },
    /// `match`, whose parts have a block or `pass`.
    Match(Box<Match<Else>>),
    For {
        name: Word,
        list: Value,
        filter: Option<Value>,
        take: Option<Value>,
        block: Block,
    },
    While {
        test: Value,
        block: Block,
    },
    Wait(Value),
    WaitUntil {
        test: Value,
        limit: Value,
        otherwise: Option<Else>,
    },
    Defer(Block),
    Return(Value),
    Stop,
    Break,
    /// `continue`: the turn of the loop ends, and the loop goes on with its next.
    Continue,
    Fail(Value),
}

/// One use of an action, as a step.
#[derive(Debug, PartialEq)]
pub(crate) struct Call {
    pub(crate) name: Name,
    /// The argument that is written first, without its name.
    pub(crate) main: Option<Value>,
    /// Values that stand after it without a name. The grammar has none: they are kept so
    /// that the finding can name the parameter, once the action is known.
    pub(crate) unnamed: Vec<Value>,
    pub(crate) arguments: Vec<(Word, Value)>,
    pub(crate) retry: Option<Retry>,
    pub(crate) each: Option<Each>,
    /// The name after `as`.
    pub(crate) result: Option<Word>,
    pub(crate) otherwise: Option<Else>,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Retry {
    /// How many more times the action is used when it fails: a value, as every other
    /// bound of a step is.
    pub(crate) times: Value,
    pub(crate) wait: Option<Value>,
    pub(crate) span: Span,
}

/// The `each` of a call: one use for each element.
#[derive(Debug, PartialEq)]
pub(crate) struct Each {
    pub(crate) name: Word,
    pub(crate) list: Value,
    pub(crate) filter: Option<Value>,
    pub(crate) take: Option<Value>,
    /// The most uses that go on at a time, after `concurrent` or `parallel`.
    pub(crate) most: Option<Value>,
    /// Where the word `parallel` stands, where it is the word: the uses are apart
    /// from the run.
    pub(crate) apart: Option<Span>,
    pub(crate) span: Span,
}

/// `match VALUE { PART … }`: a value, and the parts of which the first that it fits is taken.
/// What each has is a value, or steps.
#[derive(Debug, PartialEq)]
pub(crate) struct Match<T> {
    pub(crate) of: Value,
    /// From the `{` before the parts to the `}` behind them.
    pub(crate) braces: Span,
    pub(crate) parts: Vec<MatchPart<T>>,
}

#[derive(Debug, PartialEq)]
pub(crate) struct MatchPart<T> {
    pub(crate) cases: Cases,
    /// Where they stand.
    pub(crate) head: Span,
    pub(crate) then: T,
}

/// What a part fits.
#[derive(Debug, PartialEq)]
pub(crate) enum Cases {
    /// Whatever no part before it does.
    Else(Span),
    These(Vec<Case>),
}

#[derive(Debug, PartialEq)]
pub(crate) enum Case {
    /// The name of a declared record.
    Record(Name),
    /// A value that is written.
    Written(Value),
}

impl<T> Match<T> {
    /// The names of records and the written values of its parts, in the order of the text.
    pub(crate) fn cases(&self) -> impl Iterator<Item = &Case> {
        self.parts.iter().flat_map(|part| match &part.cases {
            Cases::Else(_) => &[][..],
            Cases::These(all) => all,
        })
    }
}

/// What follows `else` after a step.
#[derive(Debug, PartialEq)]
pub(crate) enum Else {
    Pass(Span),
    Steps(Block),
}

#[derive(Debug, PartialEq)]
pub(crate) struct Value {
    pub(crate) kind: ValueKind,
    pub(crate) span: Span,
}

#[derive(Debug, PartialEq)]
pub(crate) enum ValueKind {
    None,
    Bool(bool),
    Int(i64),
    Num(Num),
    Duration(Duration),
    /// A text in quotes; `double` says in which.
    Text {
        text: Box<str>,
        double: bool,
    },
    /// Bytes in hexadecimal digits, `x"…"`.
    Bytes(Box<[u8]>),
    /// A text with values, `f"…"`.
    TextWith(Vec<TextPart>),
    Pattern(Box<str>),
    Name(Name),
    /// A function, or a fact with arguments, with what stands in its brackets.
    Call {
        name: Name,
        arguments: Vec<Argument>,
    },
    List(Vec<Value>),
    /// `[VALUE for NAME in LIST where VALUE take VALUE]`, and with a key a record:
    /// `{(VALUE): VALUE for NAME in LIST where VALUE take VALUE}`
    Build(Box<Build>),
    Record(Vec<Field>),
    /// `fails FAILURE` in place of a value, where an example says what a fact or an action
    /// gives: what stands after `fails`. It is the value of a field and nothing else.
    Fails(Box<Value>),
    /// `any NAME in LIST where VALUE`, and `all`, `count`, `first`.
    Search(Box<Search>),
    /// A value in round brackets with a `let` at its head.
    Body(Box<Body>),
    /// A value with fields or places after it: `a.b`, `a[0]`.
    Piece {
        base: Box<Value>,
        places: Vec<Place>,
    },
    Negative(Box<Value>),
    /// `not`, written `times` times before a value.
    Not {
        times: u32,
        value: Box<Value>,
    },
    /// `a + b - c`, and `a * b / c % d`.
    Chain {
        first: Box<Value>,
        rest: Vec<(Operator, Value)>,
    },
    /// `a ?? b ?? c`
    Default(Vec<Value>),
    Test {
        left: Box<Value>,
        compare: Compare,
        right: Box<Value>,
    },
    And(Vec<Value>),
    Or(Vec<Value>),
    /// `if c then a else if d then b else e`: the conditions with their values, and the last one.
    If {
        arms: Vec<(Value, Value)>,
        otherwise: Box<Value>,
    },
    /// `match`, whose parts have a value.
    Match(Box<Match<Value>>),
}

#[derive(Debug, PartialEq)]
pub(crate) enum TextPart {
    Text(Box<str>),
    /// A text whose last line is the white space that the later lines of the value behind it
    /// get: nothing else stands before the braces of that on their line of a text block. This
    /// is said of the text, since a second kind of value would make each part larger.
    Aligns(Box<str>),
    Value(Value),
}

impl TextPart {
    /// The value that it is, where it is no text.
    pub(crate) fn value(&self) -> Option<&Value> {
        match self {
            Self::Text(_) | Self::Aligns(_) => None,
            Self::Value(value) => Some(value),
        }
    }
}

#[derive(Debug, PartialEq)]
pub(crate) struct Argument {
    pub(crate) name: Option<Word>,
    pub(crate) value: Given,
}

/// What is given to a function: a value, or a function written where it is given.
#[derive(Debug, PartialEq)]
pub(crate) enum Given {
    Value(Value),
    Function { name: Word, value: Value },
}

#[derive(Debug, PartialEq)]
pub(crate) struct Build {
    /// The name of the field that each element gives, where a record is built.
    pub(crate) key: Option<Value>,
    pub(crate) value: Value,
    pub(crate) name: Word,
    pub(crate) list: Value,
    pub(crate) filter: Option<Value>,
    pub(crate) take: Option<Value>,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Field {
    pub(crate) key: Key,
    pub(crate) value: Value,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Key {
    Word(Word),
    Text(Word),
    Computed(Value),
    /// A call of a fact or of an action, for which an example says what it gives:
    /// `file.read("a.txt")`. It is a [`ValueKind::Call`] whose arguments are written whole.
    Use(Value),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Quantity {
    Any,
    All,
    Count,
    First,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Search {
    pub(crate) quantity: Quantity,
    pub(crate) name: Word,
    pub(crate) list: Value,
    pub(crate) filter: Option<Value>,
}

/// A value with the names that a `let` at its head gives.
#[derive(Debug, PartialEq)]
pub(crate) struct Body {
    pub(crate) lets: Vec<(Word, Value)>,
    pub(crate) value: Value,
}

/// A field or a place of a value.
#[derive(Debug, PartialEq)]
pub(crate) enum Place {
    Field(Word),
    At(Value),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Operator {
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Compare {
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    In,
    NotIn,
    Starts,
    Ends,
    Matches,
}

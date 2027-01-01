//! The marks of a text: each part of it with what the reader found it to be, for an
//! editor that shows a name as what it is (RFC 0020, "Semantic tokens").
//!
//! The tokens say what is a comment, a text, a number or a mark of an operation. The
//! tree says which words are names, and the file and the place say of each name what it
//! is, in the order in which the reader of names looks for it. A word that the tree has
//! as no name is a word of the language.
//!
//! A text with an error has the marks of the parts that could be read: nothing is found
//! or told here, and a name that is nothing has no mark.
//!
//! A name that a file gives has where it is given as well, for an editor that goes
//! there, shows its uses and gives it another name (RFC 0020, "Where a name is given").

use crate::tables::HashMap;
use std::borrow::Cow;
use std::fmt;

use crate::finding::Finding;
use crate::functions::function_named;
use crate::host::{Host, Mounted};
use crate::parse;
use crate::span::Span;
use crate::token::{self, Kind, Mark as Sign, VALUE_WORDS, WORDS};
use crate::tree::{
    Argument, Block, Body, Call, Case, Declared, Else, File, FunctionBody, Given, ItemKind, Key,
    Match, ModifierKind, Name, Param, Place, PlaceOf, Rule, Step, StepKind, TextPart, Then, Type,
    Value, ValueKind, Word,
};

/// What a part of a text is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum What {
    /// A comment, from its `#` to the end of its line.
    Comment,
    /// A text in quotes, and of a text with values its quotes and what is plain in it.
    Text,
    /// A pattern, `re` with its text.
    Pattern,
    /// A number or a duration.
    Number,
    /// A mark of an operation, as `+`, `==`, `??` and `=>`.
    Operator,
    /// A word of the language, where it is read as one.
    Word,
    /// A function of the language.
    FunctionOfLanguage,
    /// A function of the file or of a file that it uses, and an answer of an event.
    Function,
    /// An action of the host.
    ActionOfHost,
    /// An action of the file or of a file that it uses.
    Action,
    /// A fact of the host, `event` and `failed` where they are, and `math.pi`.
    Fact,
    /// A `let` of the file.
    Let,
    /// A kept value.
    Kept,
    /// A name of the steps or of a value.
    Name,
    /// A parameter.
    Parameter,
    /// The name of an argument where it is given, as `within=`.
    Argument,
    /// A field after a name, and a key of a record.
    Field,
    /// An event in the head of a rule, and the name of the lines of a source.
    Event,
    /// A file's name for a file that it uses.
    File,
    /// The name of a place.
    Place,
    /// The type of a parameter.
    Type,
}

/// Where the name of a mark is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GivenAt {
    /// In the text: at the byte where the mark that gives it begins. The mark that
    /// gives a name has its own byte.
    Here(u32),
    /// In a file that the text uses: a function, an action or a `let` of that file,
    /// which the mark names. `file` is the byte where the text gives its name for the
    /// file.
    Item {
        /// Where the text gives its name for the file.
        file: u32,
    },
    /// In a file that the text uses: a parameter of a function or an action of that
    /// file, which the mark names.
    Parameter {
        /// Where the text gives its name for the file.
        file: u32,
        /// The bytes at which the text names the function or the action.
        item: (u32, u32),
    },
}

/// A part of a text with what it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    /// What the part is.
    pub what: What,
    /// Whether the name is given here: after `let`, in a head, after `as`.
    pub given: bool,
    /// The bytes of the part: from where it begins up to past its end.
    pub bytes: (u32, u32),
    /// Where the name is given, for a name that a file gives. Nothing for a name of
    /// the host or of the language, and for what is no name.
    pub given_at: Option<GivenAt>,
}

/// An item of a file: a line of its own that gives a name, a rule, an example.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// The bytes of the item.
    pub bytes: (u32, u32),
    /// The name that the item gives, with what it is: a function, an action, a `let`,
    /// a kept value, or the name for a file that is used.
    pub name: Option<(What, String)>,
    /// The bytes at which the item writes that name.
    pub named: Option<(u32, u32)>,
    /// The parameters of the head of a function or of an action, each as the bytes
    /// at which its name is written.
    pub params: Vec<(u32, u32)>,
    /// The path of the file that a `use` names, and the bytes of the text that
    /// writes it.
    pub path: Option<(String, (u32, u32))>,
    /// The comment lines directly above the item, each without its `#`.
    pub comment: Vec<(u32, u32)>,
}

/// The marks of a text, and its items.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    /// The marks in the order of the text. No two of them overlap.
    pub marks: Vec<Mark>,
    /// The items of the file, in the order of the text.
    pub items: Vec<Item>,
    /// Whether all of the text was read: no part of it was given up. In a text that
    /// was not, a name may stand where no mark is.
    pub whole: bool,
    /// The names that the file gives where they are written in quotes: a key of the
    /// record that an example is given, which names a parameter or a kept value as
    /// the same key without quotes does. Each with the bytes of the name between its
    /// quotes, and the byte at which the name is given, in the order of the text.
    pub quoted: Vec<((u32, u32), u32)>,
    /// The names whose words stand apart, each as the bytes from its first word up to
    /// past its last, in the order of the text. Such a name has a mark for each part
    /// of it that is written in one piece: the marks inside its bytes that are no
    /// comments are its parts, and [`Marks::name_of`] puts them together.
    pub apart: Vec<(u32, u32)>,
}

impl Marks {
    /// The name that a mark is of, as a name is written, and the bytes of that name
    /// in the text: from its first word up to past its last.
    ///
    /// For a name that is written in one piece, and for a mark of anything that is no
    /// name, that is the text of the mark and its bytes. A name whose words stand
    /// apart has a mark for each of its parts, and each part tells of the name whole:
    /// its parts together, without the white space and the comments between them. So
    /// what reads the names of a text reads `desk. now` as `desk.now` at each of its
    /// parts, and the bytes are the same at each: by them the parts of one name are
    /// told from a name that is written twice. A comment between two parts is no
    /// part: it is told as itself.
    ///
    /// `text` is the text that the marks are of: `None` for a mark whose bytes are
    /// not in it.
    #[must_use]
    pub fn name_of<'a>(&self, text: &'a str, mark: &Mark) -> Option<(Cow<'a, str>, (u32, u32))> {
        let written = |bytes: (u32, u32)| text.get(bytes.0 as usize..bytes.1 as usize);
        // The names that stand apart are in the order of the text, and no two of them
        // share a byte: the first that ends after the mark begins is the only one
        // that may hold it.
        let at = self.apart.partition_point(|name| name.1 <= mark.bytes.0);
        let holds = |name: &&(u32, u32)| name.0 <= mark.bytes.0 && mark.bytes.1 <= name.1;
        let name = self.apart.get(at).filter(holds);
        let Some(&(from, to)) = name.filter(|_| mark.what != What::Comment) else {
            return written(mark.bytes).map(|name| (Cow::Borrowed(name), mark.bytes));
        };
        let first = self.marks.partition_point(|part| part.bytes.0 < from);
        let parts = self.marks[first..]
            .iter()
            .take_while(|part| part.bytes.1 <= to)
            .filter(|part| part.what != What::Comment);
        let name: Option<String> = parts.map(|part| written(part.bytes)).collect();
        name.map(|name| (Cow::Owned(name), (from, to)))
    }
}

/// The marks of a text that is read at the place of a host.
///
/// No file that the text uses is read: a name that it takes from one is shown by how
/// it is written, as a function where brackets follow it and as an action where it
/// begins a step.
pub fn marks(source: &str, host: &Host) -> Marks {
    let limit = usize::try_from(host.place().limits().file).unwrap_or(usize::MAX);
    if source.len() > limit {
        return Marks::default();
    }
    let parsed = parse::parse(source, limit);
    let mut marker = Marker::new(host);
    marker.file(&parsed.file);
    let mut quoted = marker.quoted;
    quoted.sort();
    let mut names = marker.out;
    names.sort_by_key(|(span, ..)| (span.start, span.end));
    // No two names overlap: a part that a second one would share stays the first's.
    let mut end = 0;
    names.retain(|(span, ..)| {
        let apart = span.start >= end && span.end > span.start;
        debug_assert!(apart, "two names share the bytes {span:?}");
        if apart {
            end = span.end;
        }
        apart
    });
    let named = |span: Span| {
        let at = names.partition_point(|(name, ..)| name.end <= span.start);
        names
            .get(at)
            .is_some_and(|(name, ..)| name.start <= span.start)
    };

    let lexed = token::lex(source);
    let mut marks: Vec<Mark> = Vec::new();
    let mut mark = |what: What, span: Span| {
        marks.push(Mark {
            what,
            given: false,
            bytes: (span.start, span.end),
            given_at: None,
        });
    };
    let mut before = if source.starts_with('\u{feff}') {
        '\u{feff}'.len_utf8() as u32
    } else {
        0
    };
    // Whether the text is read, for each text with values that is open, and inside it
    // for each value: between the pieces of a text there is no comment.
    let mut plain: Vec<bool> = Vec::new();
    for (at, token) in lexed.tokens.iter().enumerate() {
        // What stands between two tokens is white space and comments.
        if plain.last() != Some(&true) {
            comments(source, before, token.span.start, &mut mark);
        }
        before = token.span.end.max(before);
        match token.kind {
            Kind::TextOpen => plain.push(true),
            Kind::ValueOpen(_) => plain.push(false),
            Kind::ValueClose | Kind::TextClose => {
                plain.pop();
            }
            _ => {}
        }
        let what = match token.kind {
            Kind::Word if named(token.span) => continue,
            Kind::Word => {
                let word = token.span.of(source);
                if !WORDS.contains(&word) && !VALUE_WORDS.contains(&word) {
                    continue;
                }
                if !of_the_language(source, &lexed.tokens, at, &named) {
                    continue;
                }
                What::Word
            }
            Kind::Int | Kind::Num | Kind::Duration => What::Number,
            Kind::Text(_)
            | Kind::Bytes(_)
            | Kind::TextOpen
            | Kind::TextPiece(_)
            | Kind::TextClose => What::Text,
            Kind::Pattern(_) => What::Pattern,
            Kind::Mark(sign) if is_operator(sign) => What::Operator,
            Kind::Mark(_) | Kind::ValueOpen(_) | Kind::ValueClose | Kind::End => continue,
        };
        if token.span.end > token.span.start && !named(token.span) {
            mark(what, token.span);
        }
    }
    comments(source, before, source.len() as u32, &mut mark);
    let mut apart = Vec::new();
    for (span, what, given, given_at) in &names {
        let Some(what) = *what else {
            continue;
        };
        let had = marks.len();
        marks.extend(parts(&lexed.tokens, *span).map(|bytes| Mark {
            what,
            given: *given,
            bytes,
            given_at: *given_at,
        }));
        if marks.len() > had + 1 {
            apart.push((span.start, span.end));
        }
    }
    marks.sort_by_key(|mark| mark.bytes);
    let mut end = 0;
    marks.retain(|mark| {
        let apart = mark.bytes.0 >= end;
        debug_assert!(apart, "two marks share the bytes {:?}", mark.bytes);
        if apart {
            end = mark.bytes.1;
        }
        apart
    });
    Marks {
        marks,
        items: parsed.file.items.iter().map(item_of).collect(),
        whole: parsed.whole,
        quoted,
        apart,
    }
}

/// Whether a word of the vocabulary that no name of the tree covers is a word of the
/// language where it stands (RFC 0017, "Words that are read by their place").
///
/// The tree holds every name of a text that was read whole, so in such a text each of
/// these words is one of the language, and nothing here says otherwise. In a part that
/// the reader gave up there is no tree, and the tokens beside a word say what the
/// grammar would: after a dot on its line it is a name; before `=` it is a name that
/// is given a value; after a word that a name follows it is that name; and `each`,
/// `any`, `all`, `count` and `first` are the language's only before a name and `in`.
/// A word on the line after a dot is a name inside brackets alone, which the tokens
/// beside it do not tell: it is taken for what it is at the head of a line.
fn of_the_language(
    source: &str,
    tokens: &[token::Token],
    at: usize,
    named: &impl Fn(Span) -> bool,
) -> bool {
    let word = tokens[at].span.of(source);
    let before = at.checked_sub(1).map(|at| tokens[at]);
    let after = |by: usize| tokens.get(at + by);
    let is_word =
        |token: Option<&token::Token>| token.is_some_and(|token| token.kind == Kind::Word);
    if before.is_some_and(|dot| dot.kind == Kind::Mark(Sign::Dot) && dot.line == tokens[at].line) {
        return false;
    }
    if matches!(word, "each" | "any" | "all" | "count" | "first") {
        return is_word(after(1))
            && is_word(after(2))
            && after(2).is_some_and(|token| token.span.of(source) == "in");
    }
    if parse::NEVER.contains(&word) {
        return true;
    }
    if after(1).is_some_and(|token| {
        matches!(
            token.kind,
            Kind::Mark(Sign::Is | Sign::Add | Sign::Other(_))
        )
    }) {
        return false;
    }
    !before.is_some_and(|token| {
        token.kind == Kind::Word
            && !named(token.span)
            && matches!(
                token.span.of(source),
                "let" | "as" | "for" | "fn" | "keep" | "action" | "set" | "each"
            )
    })
}

/// What does not hold of the marks of a text ([`marks_checked`]).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MarksError {
    /// A mark is empty, shares a byte with the mark before it, or lies outside the
    /// text or inside a character.
    Apart {
        /// What the mark says its part is.
        what: What,
        /// The bytes of the mark: from the first, to the one after its last.
        bytes: (u32, u32),
    },
    /// A word of a text without an error has no mark.
    Unmarked {
        /// The word.
        word: String,
        /// The byte of the text that the word begins at.
        at: u32,
    },
}

impl fmt::Display for MarksError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Apart {
                what,
                bytes: (from, to),
            } => write!(
                f,
                "the mark {what:?} at bytes {from} to {to} is empty, shares a byte with the mark before it, or lies outside the text or inside a character"
            ),
            Self::Unmarked { word, at } => write!(
                f,
                "the word `{word}` at byte {at} of a text without an error has no mark"
            ),
        }
    }
}

impl std::error::Error for MarksError {}

/// Finds the marks as [`marks`] does, and checks them (RFC 0020, invariant 5): they
/// stand in the order of the text, none is empty, none shares a byte with another,
/// and each lies between two characters of the text. Where the text has no error at
/// the place, each of its words has a mark.
///
/// # Errors
///
/// One of these does not hold: the error says which, and of which mark or word.
pub fn marks_checked(source: &str, host: &Host) -> Result<Marks, MarksError> {
    let found = marks(source, host);
    let mut end = 0;
    for mark in &found.marks {
        let (from, to) = (mark.bytes.0 as usize, mark.bytes.1 as usize);
        if from < end || to <= from || source.get(from..to).is_none() {
            return Err(MarksError::Apart {
                what: mark.what,
                bytes: mark.bytes,
            });
        }
        end = to;
    }
    if crate::check(source, host).iter().any(Finding::is_error) {
        return Ok(found);
    }
    for token in token::lex(source).tokens {
        if token.kind != Kind::Word {
            continue;
        }
        let at = found
            .marks
            .partition_point(|mark| mark.bytes.1 <= token.span.start);
        let holds =
            |mark: &Mark| mark.bytes.0 <= token.span.start && token.span.end <= mark.bytes.1;
        if !found.marks.get(at).is_some_and(holds) {
            return Err(MarksError::Unmarked {
                word: token.span.of(source).to_owned(),
                at: token.span.start,
            });
        }
    }
    Ok(found)
}

fn item_of(item: &crate::tree::Item) -> Item {
    let mut params: &[Param] = &[];
    let mut used = None;
    let name = match &item.kind {
        ItemKind::Use {
            name,
            path,
            path_span,
            ..
        } => {
            used = Some((path.to_string(), (path_span.start, path_span.end)));
            Some((What::File, name))
        }
        ItemKind::Let { name, .. } => Some((What::Let, name)),
        ItemKind::Keep { name, .. } => Some((What::Kept, name)),
        ItemKind::Function(function) => {
            params = &function.params;
            Some((What::Function, &function.name))
        }
        ItemKind::Record(declared) => Some((What::Function, &declared.name)),
        ItemKind::Action(action) => {
            params = &action.params;
            Some((What::Action, &action.name))
        }
        ItemKind::Place(_) | ItemKind::Rule(_) | ItemKind::Example(_) => None,
    };
    let written = |param: &Param| (param.name.span.start, param.name.span.end);
    Item {
        bytes: (item.span.start, item.span.end),
        name: name.map(|(what, name)| (what, name.text.to_string())),
        named: name.map(|(_, name)| (name.span.start, name.span.end)),
        params: params.iter().map(written).collect(),
        path: used,
        comment: item
            .comment
            .iter()
            .map(|line| (line.start, line.end))
            .collect(),
    }
}

/// The parts of a name that are written in one piece, each as its bytes: the name
/// whole where nothing but its dots stands between its words, which is how a name is
/// written, and each run of its words and dots where white space, the end of a line
/// or a comment stands between two of them. So no mark holds a comment, which has
/// its own. What is marked as a name is made of whole tokens, so one lies in it.
fn parts(tokens: &[token::Token], name: Span) -> impl Iterator<Item = (u32, u32)> {
    let from = tokens.partition_point(|token| token.span.start < name.start);
    let inside = tokens[from..]
        .iter()
        .take_while(move |token| token.span.end <= name.end)
        .map(|token| token.span);
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for span in inside {
        match runs.last_mut() {
            Some(run) if run.1 == span.start => run.1 = span.end,
            _ => runs.push((span.start, span.end)),
        }
    }
    debug_assert!(!runs.is_empty(), "the name at {name:?} holds no token");
    runs.into_iter()
}

/// The comments in a part of the text that holds no token.
fn comments(source: &str, from: u32, to: u32, mark: &mut impl FnMut(What, Span)) {
    let Some(between) = source.get(from as usize..to as usize) else {
        return;
    };
    let mut at = 0;
    while let Some(found) = between[at..].find('#') {
        let start = at + found;
        let end = between[start..]
            .find('\n')
            .map_or(between.len(), |end| start + end);
        let text = between[start..end].trim_end_matches('\r');
        let begins = from as usize + start;
        mark(What::Comment, Span::new(begins, begins + text.len()));
        at = end;
    }
}

/// Whether a mark of the text stands for an operation.
const fn is_operator(sign: Sign) -> bool {
    matches!(
        sign,
        Sign::Equal
            | Sign::NotEqual
            | Sign::Less
            | Sign::LessEqual
            | Sign::Greater
            | Sign::GreaterEqual
            | Sign::Default
            | Sign::Arrow
            | Sign::Add
            | Sign::Other(_)
            | Sign::Plus
            | Sign::Minus
            | Sign::Star
            | Sign::Slash
            | Sign::Percent
            | Sign::AndAnd
            | Sign::OrOr
            | Sign::Bang
    )
}

/// What a call uses, for the names of its arguments.
#[derive(Clone, Copy)]
enum Callee<'a> {
    /// A function or an action of the file, with the parameters of its head.
    Own(&'a [Param]),
    /// One of a file that is used: where the name for the file is given, and where
    /// the text names the function or the action.
    Used { file: u32, item: Span },
    /// One of the host or of the language, or nothing.
    Other,
}

/// Goes through the tree and says of each name what it is.
struct Marker<'a> {
    host: &'a Host,
    /// Each name with what it is, or with nothing where it is none, whether it is
    /// given there, and where it is given.
    out: Vec<(Span, Option<What>, bool, Option<GivenAt>)>,
    /// The names that are written in quotes, as [`Marks::quoted`] has them.
    quoted: Vec<((u32, u32), u32)>,
    /// The names that the items of the file give, each with the byte at which it is
    /// given: where a file gives a name twice, the first is the name.
    lets: HashMap<&'a str, u32>,
    keeps: HashMap<&'a str, u32>,
    functions: HashMap<&'a str, u32>,
    actions: HashMap<&'a str, u32>,
    uses: HashMap<&'a str, u32>,
    /// The parameters of the heads of the functions and of the actions of the file.
    heads_of_functions: HashMap<&'a str, &'a [Param]>,
    heads_of_actions: HashMap<&'a str, &'a [Param]>,
    /// The names of the values and of the steps that are open, the innermost last,
    /// each with the byte at which it is given.
    locals: HashMap<&'a str, Vec<(What, u32)>>,
    /// The names that each open block gave.
    scopes: Vec<Vec<&'a str>>,
    /// Whether a rule is read: `event` is there.
    in_rule: bool,
    /// Whether the block after an `else` is read: `failed` is there.
    failed: bool,
    /// The answers that every event of the rule takes.
    answers: Vec<&'a str>,
}

impl<'a> Marker<'a> {
    fn new(host: &'a Host) -> Self {
        Self {
            host,
            out: Vec::new(),
            quoted: Vec::new(),
            lets: HashMap::default(),
            keeps: HashMap::default(),
            functions: HashMap::default(),
            actions: HashMap::default(),
            uses: HashMap::default(),
            heads_of_functions: HashMap::default(),
            heads_of_actions: HashMap::default(),
            locals: HashMap::default(),
            scopes: Vec::new(),
            in_rule: false,
            failed: false,
            answers: Vec::new(),
        }
    }

    /// A name of the host or of the language, and what no file gives.
    fn mark(&mut self, span: Span, what: What) {
        self.out.push((span, Some(what), false, None));
    }

    /// A use of a name that a file gives.
    fn named(&mut self, span: Span, what: What, at: GivenAt) {
        self.out.push((span, Some(what), false, Some(at)));
    }

    fn given(&mut self, word: &Word, what: What) {
        let here = GivenAt::Here(word.span.start);
        self.out.push((word.span, Some(what), true, Some(here)));
    }

    /// A name that is nothing: it is still a name, and no word of the language.
    fn nothing(&mut self, span: Span) {
        self.out.push((span, None, false, None));
    }

    /// The name of an argument: it names a parameter of what the call uses.
    fn argument(&mut self, name: &Word, callee: Callee<'a>) {
        let at = match callee {
            Callee::Own(params) => params
                .iter()
                .find(|param| param.name.text == name.text)
                .map(|param| GivenAt::Here(param.name.span.start)),
            Callee::Used { file, item } => Some(GivenAt::Parameter {
                file,
                item: (item.start, item.end),
            }),
            Callee::Other => None,
        };
        self.out.push((name.span, Some(What::Argument), false, at));
    }

    fn fields(&mut self, words: &[Word]) {
        for word in words {
            self.mark(word.span, What::Field);
        }
    }

    fn open(&mut self) {
        self.scopes.push(Vec::new());
    }

    fn close(&mut self) {
        for name in self.scopes.pop().unwrap_or_default() {
            if let Some(given) = self.locals.get_mut(name) {
                given.pop();
            }
        }
    }

    /// Gives a name to what follows, to the end of its block.
    fn declare(&mut self, name: &'a Word, what: What) {
        self.given(name, what);
        let given = (what, name.span.start);
        self.locals.entry(&name.text).or_default().push(given);
        match self.scopes.last_mut() {
            Some(scope) => scope.push(&name.text),
            None => self.scopes.push(vec![&name.text]),
        }
    }

    fn local(&self, word: &str) -> Option<(What, u32)> {
        self.locals.get(word)?.last().copied()
    }

    fn file(&mut self, file: &'a File) {
        // A function may be used above the line that writes it.
        for item in &file.items {
            match &item.kind {
                ItemKind::Let { name, .. } => {
                    self.lets.entry(&name.text).or_insert(name.span.start);
                }
                ItemKind::Keep { name, .. } => {
                    self.keeps.entry(&name.text).or_insert(name.span.start);
                }
                ItemKind::Function(function) => {
                    let name = &function.name;
                    self.functions.entry(&name.text).or_insert(name.span.start);
                    let head = self.heads_of_functions.entry(&name.text);
                    head.or_insert(&function.params);
                }
                ItemKind::Record(declared) => {
                    let name = &declared.name;
                    self.functions.entry(&name.text).or_insert(name.span.start);
                }
                ItemKind::Action(action) => {
                    let name = &action.name;
                    self.actions.entry(&name.text).or_insert(name.span.start);
                    let head = self.heads_of_actions.entry(&name.text);
                    head.or_insert(&action.params);
                }
                ItemKind::Use { name, .. } => {
                    self.uses.entry(&name.text).or_insert(name.span.start);
                }
                ItemKind::Place(_) | ItemKind::Rule(_) | ItemKind::Example(_) => {}
            }
        }
        let after = crate::names::stood_after(file);
        for (item, after) in file.items.iter().zip(after) {
            match &item.kind {
                ItemKind::Place(line) => {
                    if let PlaceOf::Name(word) = &line.place {
                        self.mark(word.span, What::Place);
                    }
                    if let Some(name) = &line.lines {
                        self.mark(name.span(), What::Event);
                    }
                }
                ItemKind::Use { name, .. } => self.given(name, What::File),
                ItemKind::Let { name, value } => {
                    self.given(name, What::Let);
                    self.value(value);
                }
                ItemKind::Keep { name, value } => {
                    self.given(name, What::Kept);
                    self.value(value);
                }
                ItemKind::Function(function) => {
                    self.given(&function.name, What::Function);
                    self.params(&function.params);
                    match &function.body {
                        FunctionBody::Value(body) => self.body(body),
                        FunctionBody::Steps(block) => self.block(block),
                    }
                    self.close();
                }
                ItemKind::Record(declared) => self.declared(declared),
                ItemKind::Action(action) => {
                    self.given(&action.name, What::Action);
                    self.params(&action.params);
                    self.block(&action.block);
                    self.close();
                }
                ItemKind::Rule(rule) => self.rule(rule),
                ItemKind::Example(example) => {
                    if crate::names::of_steps(file, after, example) {
                        // The example of the action or of the rule that it stands
                        // after: its record gives the parameters of that action.
                        let params = match after.map(|after| &file.items[after].kind) {
                            Some(ItemKind::Action(action)) => {
                                self.heads_of_actions.get(&*action.name.text).copied()
                            }
                            _ => None,
                        };
                        self.given_to(&example.value, params.unwrap_or_default());
                    } else {
                        self.value(&example.value);
                        if let Some(given) = &example.given {
                            self.given_to(given, &[]);
                        }
                    }
                    if let Some(wanted) = &example.wanted {
                        self.value(wanted);
                    }
                    if let Some(keeps) = &example.keeps {
                        self.given_to(keeps, &[]);
                    }
                }
            }
        }
    }

    /// What an example is given, or says to be kept. A key of a record that is written there names what
    /// the example gives a value to: a parameter of the action of the example, or a
    /// kept value of the file. Any other key is a field, and what is no written
    /// record is a value like any other.
    fn given_to(&mut self, given: &'a Value, params: &'a [Param]) {
        let ValueKind::Record(fields) = &given.kind else {
            return self.value(given);
        };
        for field in fields {
            match &field.key {
                Key::Word(word) | Key::Text(word) => {
                    let param = params.iter().find(|param| param.name.text == word.text);
                    let named = match param {
                        Some(param) => Some((What::Parameter, param.name.span.start)),
                        None => self.keeps.get(&*word.text).map(|at| (What::Kept, *at)),
                    };
                    let in_quotes = matches!(field.key, Key::Text(_));
                    // A text that is written with nothing but the name between its
                    // quotes: one with an escape is longer.
                    let plain = word.span.end - word.span.start == word.text.len() as u32 + 2;
                    match named {
                        Some((what, at)) if !in_quotes => {
                            self.named(word.span, what, GivenAt::Here(at));
                        }
                        Some((_, at)) if plain => {
                            let between = (word.span.start + 1, word.span.end - 1);
                            self.quoted.push((between, at));
                        }
                        // A key that is written as a text is a text.
                        _ if in_quotes => {}
                        _ => self.mark(word.span, What::Field),
                    }
                }
                Key::Computed(key) => self.value(key),
                Key::Use(call) => self.given_for(call),
            }
            self.value(&field.value);
        }
    }

    /// A call for which something is given: one of a fact as in a value, and one of an
    /// action, which stands in no value.
    fn given_for(&mut self, call: &'a Value) {
        match &call.kind {
            ValueKind::Call { name, arguments }
                if matches!(self.host.action(&name.text()), Mounted::Here(_)) =>
            {
                self.mark(name.span(), What::Action);
                self.arguments(arguments, Callee::Other);
            }
            _ => self.value(call),
        }
    }

    /// The parameters of a head: what each may be left out with is read before any of
    /// them is a name, and they are names in the block that this opens.
    fn params(&mut self, params: &'a [Param]) {
        for param in params {
            if let Some(default) = &param.default {
                self.value(default);
            }
        }
        self.open();
        for param in params {
            self.declare(&param.name, What::Parameter);
            if let Some((kind, span)) = &param.kind {
                self.kind(kind, *span);
            }
        }
    }

    /// A type: the words of it that name one. A type of texts is its texts.
    fn kind(&mut self, mut kind: &'a Type, mut span: Span) {
        while let Type::ListOf(of) = kind {
            (kind, span) = (&of.0, of.1);
        }
        match kind {
            Type::OneOf(_) => {}
            Type::Named(name) => self.type_name(name),
            _ => self.mark(span, What::Type),
        }
    }

    /// The name of a declared record where it stands for what it reads.
    fn type_name(&mut self, name: &'a Name) {
        let first = &name.words[0];
        let own = self.functions.get(&*first.text).copied();
        let used = self.uses.get(&*first.text).copied();
        match (own, used) {
            (Some(at), _) if name.words.len() == 1 => {
                self.named(first.span, What::Type, GivenAt::Here(at));
            }
            // A record of another file, behind the name that this one has for it.
            (_, Some(file)) if name.words.len() > 1 => {
                self.named(first.span, What::File, GivenAt::Here(file));
                self.of_used(file, &name.words, What::Type);
            }
            _ => self.nothing(name.span()),
        }
    }

    /// A declared record: its name, which is a type where it is given, and its fields with
    /// their types.
    fn declared(&mut self, declared: &'a Declared) {
        self.given(&declared.name, What::Type);
        for name in declared.several() {
            self.type_name(name);
        }
        if let Some((kind, span)) = declared.list() {
            self.kind(kind, span);
        }
        for field in declared.fields() {
            // One in quotes is a text, as in a record.
            let Span { start, end } = field.name.span;
            if (end - start) as usize == field.name.text.len() {
                self.mark(field.name.span, What::Field);
            }
            self.kind(&field.kind.0, field.kind.1);
            if let Some(default) = &field.default {
                self.value(default);
            }
        }
    }

    fn rule(&mut self, rule: &'a Rule) {
        let host = self.host;
        let mut answers: Option<Vec<&'a str>> = None;
        for trigger in &rule.triggers {
            if let Some(asked) = &trigger.asked {
                self.value(asked);
            }
            match host.event(&trigger.name.text()) {
                Mounted::Here(event) => {
                    self.mark(trigger.name.span(), What::Event);
                    // A rule on several events has the answers that all of them take.
                    let of_event = event.answers.iter().map(|answer| answer.name.as_str());
                    answers = Some(match answers {
                        None => of_event.collect(),
                        Some(so_far) => {
                            let also: Vec<&str> = of_event.collect();
                            so_far
                                .into_iter()
                                .filter(|name| also.contains(name))
                                .collect()
                        }
                    });
                }
                Mounted::NotHere | Mounted::Nothing => self.nothing(trigger.name.span()),
            }
        }
        for modifier in &rule.modifiers {
            if let ModifierKind::Held(value) | ModifierKind::Every(value) = &modifier.kind {
                self.value(value);
            }
        }
        self.in_rule = true;
        self.answers = answers.unwrap_or_default();
        if let Some(when) = &rule.when {
            self.value(when);
        }
        match &rule.then {
            Then::Value(value) => self.value(value),
            Then::Steps(block) => self.block(block),
        }
        self.in_rule = false;
        self.answers.clear();
    }

    fn block(&mut self, block: &'a Block) {
        self.open();
        for step in &block.steps {
            self.step(step);
        }
        self.close();
    }

    fn step(&mut self, step: &'a Step) {
        match &step.kind {
            StepKind::Call(call) => self.call_step(call),
            StepKind::Let { name, value } => {
                self.value(value);
                self.declare(name, What::Name);
            }
            StepKind::Set {
                name,
                places,
                value,
                ..
            } => {
                let word = &*name.text;
                let kept = self.keeps.get(word).map(|at| (What::Kept, *at));
                let of_file = || self.lets.get(word).map(|at| (What::Let, *at));
                match self.local(word).or(kept).or_else(of_file) {
                    Some((what, at)) => self.named(name.span, what, GivenAt::Here(at)),
                    None => self.nothing(name.span),
                }
                self.places(places);
                self.value(value);
            }
            StepKind::If { arms, otherwise } => {
                for (test, block) in arms {
                    self.value(test);
                    self.block(block);
                }
                if let Some(block) = otherwise {
                    self.block(block);
                }
            }
            StepKind::Match(of) => {
                self.value(&of.of);
                self.cases(of);
                for part in &of.parts {
                    if let Else::Steps(block) = &part.then {
                        self.block(block);
                    }
                }
            }
            StepKind::For {
                name,
                list,
                filter,
                take,
                block,
            } => {
                self.value(list);
                if let Some(take) = take {
                    self.value(take);
                }
                self.open();
                self.declare(name, What::Name);
                if let Some(filter) = filter {
                    self.value(filter);
                }
                self.block(block);
                self.close();
            }
            StepKind::While { test, block } => {
                self.value(test);
                self.block(block);
            }
            StepKind::WaitUntil {
                test,
                limit,
                otherwise,
            } => {
                self.value(test);
                self.value(limit);
                self.otherwise(otherwise.as_ref());
            }
            StepKind::Defer(block) => self.block(block),
            StepKind::Wait(value) | StepKind::Return(value) | StepKind::Fail(value) => {
                self.value(value);
            }
            StepKind::Stop | StepKind::Break | StepKind::Continue => {}
        }
    }

    /// The block after `else`, in which `failed` is there.
    fn otherwise(&mut self, otherwise: Option<&'a Else>) {
        if let Some(Else::Steps(block)) = otherwise {
            let outside = std::mem::replace(&mut self.failed, true);
            self.block(block);
            self.failed = outside;
        }
    }

    /// One use of an action. The list of a call for each element is read before the
    /// element is a name, and the arguments with it.
    fn call_step(&mut self, call: &'a Call) {
        if let Some(each) = &call.each {
            self.value(&each.list);
            for value in [&each.take, &each.most].into_iter().flatten() {
                self.value(value);
            }
            self.open();
            self.declare(&each.name, What::Name);
            if let Some(filter) = &each.filter {
                self.value(filter);
            }
        }
        let words = &call.name.words;
        let text = call.name.text();
        let first = &*words[0].text;
        let own = self.actions.get(first).filter(|_| words.len() == 1);
        let used = self.uses.get(first).filter(|_| words.len() > 1);
        let callee = if let Some(&at) = own {
            self.named(call.name.span(), What::Action, GivenAt::Here(at));
            Callee::Own(
                self.heads_of_actions
                    .get(first)
                    .copied()
                    .unwrap_or_default(),
            )
        } else if let Some(&file) = used {
            self.named(words[0].span, What::File, GivenAt::Here(file));
            self.of_used(file, words, What::Action)
        } else {
            if matches!(self.host.action(&text), Mounted::Here(_)) {
                self.mark(call.name.span(), What::ActionOfHost);
            } else {
                self.nothing(call.name.span());
            }
            Callee::Other
        };
        for value in call.main.iter().chain(&call.unnamed) {
            self.value(value);
        }
        for (name, value) in &call.arguments {
            self.argument(name, callee);
            self.value(value);
        }
        if let Some(retry) = &call.retry {
            self.value(&retry.times);
            if let Some(wait) = &retry.wait {
                self.value(wait);
            }
        }
        if call.each.is_some() {
            self.close();
        }
        self.otherwise(call.otherwise.as_ref());
        if let Some(result) = &call.result {
            self.declare(result, What::Name);
        }
    }

    fn places(&mut self, places: &'a [Place]) {
        for place in places {
            match place {
                Place::Field(word) => self.mark(word.span, What::Field),
                Place::At(at) => self.value(at),
            }
        }
    }

    fn body(&mut self, body: &'a Body) {
        self.open();
        for (name, value) in &body.lets {
            self.value(value);
            self.declare(name, What::Name);
        }
        self.value(&body.value);
        self.close();
    }

    fn value(&mut self, value: &'a Value) {
        match &value.kind {
            ValueKind::None
            | ValueKind::Bool(_)
            | ValueKind::Int(_)
            | ValueKind::Num(_)
            | ValueKind::Duration(..)
            | ValueKind::Bytes(_)
            | ValueKind::Text { .. }
            | ValueKind::Pattern(_) => {}
            ValueKind::TextWith(parts) => {
                for inside in parts.iter().filter_map(TextPart::value) {
                    self.value(inside);
                }
            }
            ValueKind::Name(name) => self.name(name),
            ValueKind::Call { name, arguments } => {
                let callee = self.call(name);
                self.arguments(arguments, callee);
            }
            ValueKind::List(values)
            | ValueKind::And(values)
            | ValueKind::Or(values)
            | ValueKind::Default(values) => {
                for value in values {
                    self.value(value);
                }
            }
            ValueKind::Build(build) => {
                self.value(&build.list);
                if let Some(take) = &build.take {
                    self.value(take);
                }
                self.open();
                self.declare(&build.name, What::Name);
                if let Some(filter) = &build.filter {
                    self.value(filter);
                }
                if let Some(key) = &build.key {
                    self.value(key);
                }
                self.value(&build.value);
                self.close();
            }
            ValueKind::Record(fields) => {
                for field in fields {
                    match &field.key {
                        Key::Word(word) => self.mark(word.span, What::Field),
                        // A key that is written as a text is a text.
                        Key::Text(_) => {}
                        Key::Computed(key) | Key::Use(key) => self.value(key),
                    }
                    self.value(&field.value);
                }
            }
            ValueKind::Search(search) => {
                self.value(&search.list);
                self.open();
                self.declare(&search.name, What::Name);
                if let Some(filter) = &search.filter {
                    self.value(filter);
                }
                self.close();
            }
            ValueKind::Body(body) => self.body(body),
            ValueKind::Piece { base, places } => {
                self.value(base);
                self.places(places);
            }
            ValueKind::Negative(inside)
            | ValueKind::Fails(inside)
            | ValueKind::Not { value: inside, .. } => {
                self.value(inside);
            }
            ValueKind::Chain { first, rest } => {
                self.value(first);
                for (_, value) in rest {
                    self.value(value);
                }
            }
            ValueKind::Test { left, right, .. } => {
                self.value(left);
                self.value(right);
            }
            ValueKind::If { arms, otherwise } => {
                for (test, then) in arms {
                    self.value(test);
                    self.value(then);
                }
                self.value(otherwise);
            }
            ValueKind::Match(of) => {
                self.value(&of.of);
                self.cases(of);
                for part in &of.parts {
                    self.value(&part.then);
                }
            }
        }
    }

    /// The names of records that the parts of a `match` fit.
    fn cases<T>(&mut self, of: &'a Match<T>) {
        for case in of.cases() {
            if let Case::Record(name) = case {
                self.type_name(name);
            }
        }
    }

    fn arguments(&mut self, arguments: &'a [Argument], callee: Callee<'a>) {
        for argument in arguments {
            if let Some(name) = &argument.name {
                self.argument(name, callee);
            }
            match &argument.value {
                Given::Value(value) => self.value(value),
                // A function that is written where it is given: its name is a
                // parameter in its value.
                Given::Function { name, value } => {
                    self.open();
                    self.declare(name, What::Parameter);
                    self.value(value);
                    self.close();
                }
            }
        }
    }

    /// A name in a value, in the order in which it is looked for: a name of the value
    /// or of the steps, a name of the file, `event` and `failed` where they are, and
    /// the longest beginning that is a fact of the place. The words after it are
    /// fields.
    fn name(&mut self, name: &'a Name) {
        let words = &name.words;
        let first = &*words[0].text;
        let used = self.uses.get(first).filter(|_| words.len() > 1);
        let (what, at) = if let Some(local) = self.local(first) {
            local
        } else if let Some(&at) = self.lets.get(first) {
            (What::Let, at)
        } else if let Some(&at) = self.keeps.get(first) {
            (What::Kept, at)
        } else if let Some(&file) = used {
            self.named(words[0].span, What::File, GivenAt::Here(file));
            self.named(words[1].span, What::Let, GivenAt::Item { file });
            return self.fields(&words[2..]);
        } else if (matches!(first, "event" | "event_name") && self.in_rule)
            || (first == "failed" && self.failed)
        {
            self.mark(words[0].span, What::Fact);
            return self.fields(&words[1..]);
        } else {
            let most = words.len().min(self.host.longest_fact());
            for count in (1..=most).rev() {
                let head: Vec<&str> = words[..count].iter().map(|word| &*word.text).collect();
                if matches!(self.host.fact(&head.join(".")), Mounted::Here(_)) {
                    self.mark(words[0].span.to(words[count - 1].span), What::Fact);
                    return self.fields(&words[count..]);
                }
            }
            if let [math, pi, fields @ ..] = &words[..]
                && (&*math.text, &*pi.text) == ("math", "pi")
            {
                self.mark(math.span.to(pi.span), What::Fact);
                return self.fields(fields);
            }
            return self.nothing(name.span());
        };
        self.named(words[0].span, what, GivenAt::Here(at));
        self.fields(&words[1..]);
    }

    /// What a call names after the name of a file: an item of that file where it is one
    /// word. No item has a dot in its name, so where there are more, the first of them is
    /// not the item that has its name.
    fn of_used(&mut self, file: u32, words: &[Word], what: What) -> Callee<'a> {
        let item = words[1].span.to(words[words.len() - 1].span);
        if words.len() > 2 {
            self.nothing(item);
            return Callee::Other;
        }
        self.named(item, what, GivenAt::Item { file });
        Callee::Used { file, item }
    }

    /// A name with brackets after it: a function of the file, one of a file that it
    /// uses, a fact with arguments, an answer of the rule, or a function of the language,
    /// in the order in which the reader looks for them.
    fn call(&mut self, name: &'a Name) -> Callee<'a> {
        let words = &name.words;
        let text = name.text();
        let first = &*words[0].text;
        let own = self.functions.get(first).filter(|_| words.len() == 1);
        let used = self.uses.get(first).filter(|_| words.len() > 1);
        if let Some(&at) = own {
            self.named(name.span(), What::Function, GivenAt::Here(at));
            let head = self.heads_of_functions.get(first);
            return Callee::Own(head.copied().unwrap_or_default());
        }
        if let Some(&file) = used {
            self.named(words[0].span, What::File, GivenAt::Here(file));
            return self.of_used(file, words, What::Function);
        }
        let fact = self.host.fact(&text);
        if matches!(fact, Mounted::Here(fact) if fact.params.is_some()) {
            self.mark(name.span(), What::Fact);
        } else if self.answers.contains(&&*text) {
            self.mark(name.span(), What::Function);
        } else if function_named(&text).is_some() {
            self.mark(name.span(), What::FunctionOfLanguage);
        } else if matches!(fact, Mounted::Here(_)) {
            self.mark(name.span(), What::Fact);
        } else {
            self.nothing(name.span());
        }
        Callee::Other
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::{Pack, Place as PlaceOfHost};

    /// A place of level 3 that keeps, with a pack of two facts and a family of them,
    /// an action, and an event that takes an answer.
    fn host() -> Host {
        let pack = Pack::from_json(
            r#"{"pack": "desk", "version": 1,
                "facts": [
                  {"name": "desk.now", "type": {"type": "string"}},
                  {"name": "desk.var.*", "type": {"type": "string"}},
                  {"name": "env", "type": {"type": "object", "properties": {"size": {"type": "integer"}}},
                   "params": {"type": "object", "properties": {"name": {"type": "string"}}, "required": ["name"]}}
                ],
                "actions": [
                  {"name": "desk.say", "main": "text",
                   "params": {"type": "object", "properties": {"text": {"type": "string"}, "loud": {"type": "boolean"}},
                              "required": ["text"]}}
                ],
                "events": [
                  {"name": "desk.knock",
                   "fields": {"type": "object", "properties": {"mode": {"type": "string"}, "at": {"type": ["integer", "null"]}}},
                   "answers": [{"name": "open",
                                "params": {"type": "object", "properties": {"wide": {"type": "boolean"}}}}]}
                ]}"#,
        )
        .expect("a pack");
        let place = PlaceOfHost::from_json(
            r#"{"place": "desk", "level": 3, "packs": ["desk"], "keeps": true}"#,
        )
        .expect("a place");
        Host::new(place, vec![pack]).expect("a host")
    }

    /// The marks of a text, each as its text and what it is, with `+` where it is given.
    fn shown(source: &str) -> Vec<(String, What, bool)> {
        marks(source, &host())
            .marks
            .iter()
            .map(|mark| {
                let text = &source[mark.bytes.0 as usize..mark.bytes.1 as usize];
                (text.to_owned(), mark.what, mark.given)
            })
            .collect()
    }

    fn of(source: &str, text: &str) -> Vec<(What, bool)> {
        shown(source)
            .into_iter()
            .filter(|(marked, ..)| marked == text)
            .map(|(_, what, given)| (what, given))
            .collect()
    }

    /// A declared record gives its name as a type, a use has it as a function, and its fields
    /// have their types.
    #[test]
    fn a_declared_record_is_marked_with_its_fields_and_their_types() {
        let source = "use \"l.cotl\" as lib\n\
                      fn f(x: [one], y: lib.two) = one(x)\n\
                      record one { name: text, \"a b\": [int] = [1], of: two, kind: \"a\" | \"b\" }\n\
                      record two { size: num }\n";
        assert_eq!(
            of(source, "one"),
            [
                (What::Type, false),
                (What::Function, false),
                (What::Type, true)
            ]
        );
        // The type of another file is one too, behind the name of that file.
        assert_eq!(
            of(source, "two"),
            [(What::Type, false), (What::Type, false), (What::Type, true)]
        );
        assert_eq!(of(source, "lib"), [(What::File, true), (What::File, false)]);
        // The word before each is one of the language, as `record` is not in a type.
        assert_eq!(of(source, "record"), [(What::Word, false); 2]);
        for (text, what) in [
            ("int", What::Type),
            ("num", What::Type),
            ("name", What::Field),
            ("size", What::Field),
            ("of", What::Field),
        ] {
            assert_eq!(of(source, text), [(what, false)], "{text}");
        }
        // A type leads to where its record stands.
        let marked = marks(source, &host()).marks;
        let given = source.rfind("two").expect("the name") as u32;
        let type_of = source.find("two, kind").expect("the type") as u32;
        let at = |start: u32| marked.iter().find(|mark| mark.bytes.0 == start);
        assert!(at(given).expect("a mark").given);
        let leads = at(type_of).expect("a mark").given_at;
        assert_eq!(leads, Some(GivenAt::Here(given)), "{marked:#?}");
    }

    /// The names of which one is declared to be one are types, and lead to where they are
    /// declared.
    #[test]
    fn one_of_several_records_is_marked_with_their_names() {
        let source = "use \"l.cotl\" as lib\n\
                      record one { kind: \"one\" }\n\
                      record all = one | lib.two\n\
                      fn f(x: all) = all(x)\n";
        let own = |what, given| (what, given);
        assert_eq!(
            of(source, "all"),
            [
                own(What::Type, true),
                own(What::Type, false),
                own(What::Function, false)
            ]
        );
        assert_eq!(
            of(source, "one"),
            [own(What::Type, true), own(What::Type, false)]
        );
        assert_eq!(of(source, "two"), [own(What::Type, false)]);
        assert_eq!(
            of(source, "lib"),
            [own(What::File, true), own(What::File, false)]
        );
        let marked = marks(source, &host()).marks;
        let given = source.find("one {").expect("the name") as u32;
        let named = source.find("one |").expect("the use of it") as u32;
        let leads = marked.iter().find(|mark| mark.bytes.0 == named);
        assert_eq!(leads.expect("a mark").given_at, Some(GivenAt::Here(given)));
    }

    /// The word `match` is the language's before a value and a brace, and a name elsewhere. What
    /// a part fits is a type, and leads to the record.
    #[test]
    fn the_parts_of_a_match_are_marked_as_types() {
        let source = "record one { kind: \"one\" }\n\
                      record two { kind: \"two\" }\n\
                      record all = one | two\n\
                      fn match(x: all) = match x { one => x.kind; two => \"\" }\n\
                      action main(x: all) { match x { one pass; two { let y = match(x) } } }\n";
        let own = |what, given| (what, given);
        for name in ["one", "two"] {
            let wanted = [true, false, false, false].map(|given| own(What::Type, given));
            assert_eq!(of(source, name), wanted, "{name}");
        }
        assert_eq!(
            of(source, "match"),
            [
                own(What::Function, true),
                own(What::Word, false),
                own(What::Word, false),
                own(What::Function, false)
            ]
        );
        let marked = marks(source, &host()).marks;
        let given = source.find("two {").expect("the name") as u32;
        let named = source.find("two =>").expect("the use of it") as u32;
        let leads = marked.iter().find(|mark| mark.bytes.0 == named);
        assert_eq!(leads.expect("a mark").given_at, Some(GivenAt::Here(given)));
    }

    /// No mark holds white space, the end of a line or a comment: a name whose words
    /// stand apart has a mark for each part that is written in one piece, and the
    /// comment between them keeps its own.
    #[test]
    fn a_name_that_is_written_apart_is_marked_by_its_parts() {
        let source = "let a = (desk. # which\n  now)\nlet b = desk. now\nlet c = desk.now\n\
                      let d = desk . now\n";
        let host = host();
        assert!(
            crate::check(source, &host)
                .iter()
                .all(|found| !found.is_error()),
            "{:?}",
            crate::check(source, &host)
        );
        let fact = (What::Fact, false);
        assert_eq!(of(source, "desk."), [fact, fact]);
        assert_eq!(of(source, "now"), [fact, fact, fact]);
        assert_eq!(of(source, "desk"), [fact]);
        assert_eq!(of(source, "."), [fact]);
        assert_eq!(of(source, "desk.now"), [fact]);
        assert_eq!(of(source, "# which"), [(What::Comment, false)]);
        assert_eq!(marks_checked(source, &host).map(|_| ()), Ok(()));
        // The two that stand apart are told as such, each from its first word to its
        // last, and the one that is written in one piece is not.
        let read = marks(source, &host);
        assert_eq!(read.apart, [(9, 28), (38, 47), (73, 83)]);
        // Each part tells of its name whole, with the bytes of the name, and the
        // comment between two parts tells of itself.
        let told = |mark: &Mark| {
            let (name, bytes) = read.name_of(source, mark).expect("a mark of the text");
            (name.into_owned(), bytes)
        };
        let names: Vec<_> = read
            .marks
            .iter()
            .filter(|mark| mark.what == What::Fact)
            .collect();
        let whole = [
            (9, 28),
            (9, 28),
            (38, 47),
            (38, 47),
            (56, 64),
            (73, 83),
            (73, 83),
            (73, 83),
        ];
        assert_eq!(names.len(), whole.len());
        for (mark, bytes) in names.iter().zip(whole) {
            assert_eq!(told(mark), ("desk.now".to_owned(), bytes), "{mark:?}");
        }
        let comment = read.marks.iter().find(|mark| mark.what == What::Comment);
        let comment = comment.expect("the comment has a mark");
        assert_eq!(told(comment), ("# which".to_owned(), comment.bytes));
        // A mark of another text has no name here.
        let far = Mark {
            what: What::Fact,
            given: false,
            bytes: (200, 204),
            given_at: None,
        };
        assert_eq!(read.name_of(source, &far), None);
    }

    #[test]
    fn the_word_at_the_head_of_the_line_after_a_dot_is_what_it_is_there() {
        // The reader gives the name up at the dot, and the word below it is no word
        // of that name: it begins its own line. On the line of the dot, and inside
        // brackets, the word after a dot is a name.
        let source = "let a = desk.\nlet b = 2\nlet c = (desk.\n  if)\nlet d = desk. if\n";
        let host = host();
        let found: Vec<_> = crate::check(source, &host);
        let errors: Vec<_> = found.iter().filter(|found| found.is_error()).collect();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].bytes, (12, 13));
        let word = (What::Word, false);
        assert_eq!(of(source, "let"), [word; 4]);
        // The host has no fact `desk.if`: a name of nothing has no mark, and is no
        // word of the language either.
        assert_eq!(of(source, "if"), []);
        assert_eq!(marks_checked(source, &host).map(|_| ()), Ok(()));
    }

    #[test]
    fn a_name_is_shown_as_what_it_is() {
        let source = "use \"lib.cotl\" as lib\n\
                      let limit = 3\n\
                      keep seen = 0\n\
                      fn double(n: int) = n * 2\n\
                      # Greets.\n\
                      action greet(name, loud: bool = false) {\n\
                      \x20 let line = f\"hello {name} at {desk.now}\" # said\n\
                      \x20 desk.say line loud=loud\n\
                      \x20 set seen += double(limit) + len(split(line, \" \"))\n\
                      \x20 lib.tag env(\"HOME\").size as done else { fail failed }\n\
                      \x20 greet lib.root() + lib.main\n\
                      }\n\
                      on desk.knock mode queue 3 when event.mode == \"x\" => open(wide=true)\n";
        let host = host();
        assert!(
            crate::check(source, &host)
                .iter()
                .all(|found| !found.is_error()),
            "{:?}",
            crate::check(source, &host)
        );
        assert_eq!(
            of(source, "lib"),
            [
                (What::File, true),
                (What::File, false),
                (What::File, false),
                (What::File, false)
            ]
        );
        assert_eq!(of(source, "limit"), [(What::Let, true), (What::Let, false)]);
        assert_eq!(
            of(source, "seen"),
            [(What::Kept, true), (What::Kept, false)]
        );
        assert_eq!(
            of(source, "double"),
            [(What::Function, true), (What::Function, false)]
        );
        assert_eq!(
            of(source, "n"),
            [(What::Parameter, true), (What::Parameter, false)]
        );
        assert_eq!(of(source, "int"), [(What::Type, false)]);
        assert_eq!(of(source, "bool"), [(What::Type, false)]);
        assert_eq!(
            of(source, "greet"),
            [(What::Action, true), (What::Action, false)]
        );
        assert_eq!(
            of(source, "name"),
            [(What::Parameter, true), (What::Parameter, false)]
        );
        // `loud` is a parameter, then the name of an argument, then the parameter.
        assert_eq!(
            of(source, "loud"),
            [
                (What::Parameter, true),
                (What::Argument, false),
                (What::Parameter, false)
            ]
        );
        assert_eq!(
            of(source, "line"),
            [(What::Name, true), (What::Name, false), (What::Name, false)]
        );
        assert_eq!(of(source, "desk.now"), [(What::Fact, false)]);
        assert_eq!(of(source, "desk.say"), [(What::ActionOfHost, false)]);
        assert_eq!(of(source, "len"), [(What::FunctionOfLanguage, false)]);
        assert_eq!(of(source, "split"), [(What::FunctionOfLanguage, false)]);
        assert_eq!(of(source, "tag"), [(What::Action, false)]);
        assert_eq!(of(source, "env"), [(What::Fact, false)]);
        assert_eq!(of(source, "size"), [(What::Field, false)]);
        assert_eq!(of(source, "done"), [(What::Name, true)]);
        assert_eq!(of(source, "failed"), [(What::Fact, false)]);
        assert_eq!(of(source, "root"), [(What::Function, false)]);
        assert_eq!(of(source, "main"), [(What::Let, false)]);
        assert_eq!(of(source, "desk.knock"), [(What::Event, false)]);
        // `mode` is a word of the language in the head of the rule, and a field after
        // the dot.
        assert_eq!(
            of(source, "mode"),
            [(What::Word, false), (What::Field, false)]
        );
        assert_eq!(of(source, "event"), [(What::Fact, false)]);
        assert_eq!(of(source, "open"), [(What::Function, false)]);
        assert_eq!(of(source, "wide"), [(What::Argument, false)]);
        for word in [
            "use", "as", "let", "keep", "fn", "action", "set", "else", "fail", "on", "queue",
            "when", "true", "false",
        ] {
            assert!(
                of(source, word).iter().all(|(what, _)| *what == What::Word)
                    && !of(source, word).is_empty(),
                "{word}"
            );
        }
        assert_eq!(of(source, "# Greets."), [(What::Comment, false)]);
        assert_eq!(of(source, "# said"), [(What::Comment, false)]);
        assert_eq!(of(source, "\"lib.cotl\""), [(What::Text, false)]);
        assert_eq!(of(source, "f\""), [(What::Text, false)]);
        assert_eq!(of(source, "hello "), [(What::Text, false)]);
        assert_eq!(
            of(source, "3"),
            [(What::Number, false), (What::Number, false)]
        );
        assert_eq!(of(source, "=>"), [(What::Operator, false)]);
        assert_eq!(of(source, "+="), [(What::Operator, false)]);
    }

    /// The byte at which a word stands in a text for the nth time, counted from 0.
    fn nth(source: &str, word: &str, n: usize) -> u32 {
        let of_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let alone = |at: &usize| {
            !source[..*at].ends_with(of_word) && !source[at + word.len()..].starts_with(of_word)
        };
        let mut found = source.match_indices(word).map(|(at, _)| at);
        let at = found.by_ref().filter(alone).nth(n);
        at.unwrap_or_else(|| panic!("`{word}` stands no {n} times")) as u32
    }

    /// Where the name that stands at a byte is given.
    fn given_at(source: &str, at: u32) -> Option<GivenAt> {
        let marks = marks(source, &host()).marks;
        let mark = marks.iter().find(|mark| mark.bytes.0 == at);
        mark.unwrap_or_else(|| panic!("no mark at {at}")).given_at
    }

    /// A name is a name from where it is given to the end of what it is given for,
    /// and what is read before it is given reads the name that was there.
    #[test]
    fn a_name_is_open_from_where_it_is_given_and_no_further() {
        let source = "use \"lib.cotl\" as lib\n\
                      let x = [1]\n\
                      let r = \"r\"\n\
                      keep n = 0\n\
                      fn f(lib) = lib.pick(1)\n\
                      fn g(x, y = x) = y\n\
                      let built = [x for x in x]\n\
                      let found = any x in x where x > 0\n\
                      fn h(k) = (let k = k + 1\n\
                      \x20 k)\n\
                      let sorted = sort(x, by=x => x) + x\n\
                      action a() {\n\
                      \x20 for x in x { desk.say f\"{x}\" }\n\
                      \x20 desk.say x each x in x else { desk.say f\"{x}\" }\n\
                      \x20 desk.say \"a\" as r else { desk.say r }\n\
                      \x20 desk.say r\n\
                      \x20 let n = 1\n\
                      \x20 set n += 1\n\
                      }\n";
        let found = marks(source, &host());
        assert!(found.whole);
        let at = |word: &str, n: usize| nth(source, word, n);
        let given = |word: &str, n: usize| {
            let mark = found.marks.iter().find(|mark| mark.bytes.0 == at(word, n));
            mark.and_then(|mark| mark.given_at)
        };
        let here = |word: &str, n: usize| Some(GivenAt::Here(at(word, n)));
        // A parameter hides no name before brackets, since no value is called:
        // `lib.pick` is of the file that is used.
        let file = at("as lib", 0) + 3;
        assert_eq!(given("lib.pick", 0), Some(GivenAt::Here(file)));
        assert_eq!(given("pick", 0), Some(GivenAt::Item { file }));
        // What a parameter may be left out with is read before any parameter is a
        // name: the `x` after `=` is the `let` of the file.
        assert_eq!(given("x)", 0), here("x = [1]", 0));
        // The list of a list that is built, of a search and of a `for` is read
        // before their element is a name; the value and the condition after it.
        let of_file = here("x = [1]", 0);
        assert_eq!(given("x for", 0), here("x in x]", 0));
        assert_eq!(given("x]", 0), of_file);
        assert_eq!(given("x where", 0), of_file);
        assert_eq!(given("x > 0", 0), here("x in x where", 0));
        assert_eq!(given("x {", 0), of_file);
        assert_eq!(given("x}", 0), here("x in x {", 0));
        // A name at the head of a value is none in its own value.
        assert_eq!(given("k + 1", 0), here("k)", 0));
        assert_eq!(given("k)", 1), here("k = k", 0));
        // The parameter of a function that is given ends with it.
        assert_eq!(given("x) + x", 0), here("x => x", 0));
        assert_eq!(given("x\naction", 0), of_file);
        // The element of a call for each element is a name in its arguments, and
        // none in the block after `else`; the name after `as` is none there either,
        // and one after the step.
        assert_eq!(given("x each", 0), here("x in x else", 0));
        assert_eq!(given("x else", 0), of_file);
        assert_eq!(given("x}", 1), of_file);
        assert_eq!(given("r }", 0), here("r = \"r\"", 0));
        assert_eq!(given("r\n", 0), here("r else", 0));
        // A `set` gives a new value to the name of the steps before the kept value.
        assert_eq!(given("n += 1", 0), here("n = 1", 0));
        // The key of a record that is built reads the element as its value does.
        let source = "let xs = [1]\nlet built = {(text(x)): [x] for x in xs}\n";
        let found = marks(source, &host());
        let element = GivenAt::Here(nth(source, "x in", 0));
        for read in ["x))", "x]"] {
            let at = nth(source, read, 0);
            let mark = found.marks.iter().find(|mark| mark.bytes.0 == at);
            assert_eq!(mark.and_then(|mark| mark.given_at), Some(element), "{read}");
        }
    }

    /// The `fails` of what an example is given is a word of the language where a failure stands
    /// behind it, and a name where none does. What stands in the failure is marked as any value.
    #[test]
    fn a_failure_that_is_given_has_its_word() {
        let source = "let fails = \"x\"\n\
                      fn now() = desk.now\n\
                      example now() given {\"desk.now\": fails {code: fails}} fails {code: \"x\"}\n\
                      example now() given {desk: {now: fails \"y\"}} fails \"y\"\n\
                      example now() given {\"desk.now\": fails} gives \"x\"\n";
        let word = (What::Word, false);
        let name = (What::Let, false);
        assert_eq!(
            of(source, "fails"),
            [(What::Let, true), word, name, word, word, word, name]
        );
        assert_eq!(marks_checked(source, &host()).map(|_| ()), Ok(()));
        assert_eq!(crate::laid_out(source).as_deref(), Ok(source));
        let wide = source.replace("fails \"y\"}}", "fails   \"y\" }}");
        assert_eq!(crate::laid_out(&wide).as_deref(), Ok(source));
    }

    /// The record that an example is given names what it gives a value to.
    #[test]
    fn a_function_of_a_used_file_is_marked_where_a_parameter_has_the_files_name() {
        let source = "use \"my.cotl\" as json\nfn decode(json: text) = json.parse(json)\n";
        let found = marks(source, &host());
        let mark = |at: u32| {
            let mark = found.marks.iter().find(|mark| mark.bytes.0 == at);
            mark.map(|mark| mark.what)
        };
        let call = nth(source, "json.parse", 0);
        assert_eq!(mark(call), Some(What::File));
        assert_eq!(mark(call + 5), Some(What::Function));
        assert_eq!(mark(call + 11), Some(What::Parameter));
    }

    #[test]
    fn a_key_of_what_an_example_is_given_names_a_parameter_or_a_kept_value() {
        let source = "keep seen = 0\n\
                      action greet(name = \"nobody\", loud: bool = false) {\n\
                      \x20 desk.say name loud=loud\n\
                      \x20 set seen += 1\n\
                      }\n\
                      example {name: \"x\", \"loud\": true, seen: 2, other: 1} gives [\"desk.say\"]\n\
                      example {\"name\": \"y\", \"seen\": 1, \"lo\\u{75}d\": true} gives [\"desk.say\"]\n\
                      example seen + 1 given {seen: 2, name: 3} gives 3\n\
                      on desk.knock {\n\
                      \x20 desk.say \"x\"\n\
                      }\n\
                      example {name: 1, seen: 4, \"seen\": 5} gives [\"desk.say\"]\n\
                      example [{name: 1}][0] gives {name: 1}\n\
                      let limit = 3\n\
                      example {seen: 6} gives {seen: 6}\n";
        let found = marks(source, &host());
        assert!(found.whole);
        let at = |word: &str, n: usize| nth(source, word, n);
        let mark = |word: &str, n: usize| {
            let mark = found.marks.iter().find(|mark| mark.bytes.0 == at(word, n));
            mark.map(|mark| (mark.what, mark.given_at))
        };
        let (name, seen) = (at("name = ", 0), at("seen = 0", 0));
        let parameter = Some((What::Parameter, Some(GivenAt::Here(name))));
        let kept = Some((What::Kept, Some(GivenAt::Here(seen))));
        let field = Some((What::Field, None));
        // Of an example of an action: its parameters, and the kept values of the
        // file. Any other key is a field.
        assert_eq!(mark("name: \"x\"", 0), parameter);
        assert_eq!(mark("seen: 2, other", 0), kept);
        assert_eq!(mark("other: 1", 0), field);
        // Of an example of a value, and of one of a rule: the kept values. No
        // parameter is given there.
        assert_eq!(mark("seen: 2, name: 3", 0), kept);
        assert_eq!(mark("name: 3", 0), field);
        assert_eq!(mark("name: 1, seen: 4", 0), field);
        assert_eq!(mark("seen: 4", 0), kept);
        // A record that is no record of what an example is given has fields.
        assert_eq!(mark("name: 1}][0]", 0), field);
        assert_eq!(mark("name: 1}\nlet", 0), field);
        // A record after an item that has no steps is the value of the example,
        // and is given nothing.
        assert_eq!(mark("seen: 6} gives", 0), field);
        assert_eq!(mark("seen: 6}\n", 0), field);
        // A key in quotes is a text, and names the same where it is written with
        // nothing but the name: the bytes between its quotes, in their order.
        let between = |text: &str, n: usize| {
            let start = at(text, n) + 1;
            (start, start + text.len() as u32 - 2)
        };
        assert_eq!(
            found.quoted,
            [
                (between("\"loud\"", 0), at("loud: bool", 0)),
                (between("\"name\"", 0), name),
                (between("\"seen\"", 0), seen),
                (between("\"seen\"", 1), seen),
            ]
        );
        assert_eq!(mark("\"loud\"", 0), Some((What::Text, None)));
    }

    #[test]
    fn a_name_of_a_file_has_where_it_is_given() {
        let source = "use \"lib.cotl\" as lib\n\
                      let limit = 3\n\
                      keep seen = 0\n\
                      fn double(n: int, by = 2) = n * by\n\
                      action greet(name, loud: bool = false) {\n\
                      \x20 let line = f\"hello {name}\"\n\
                      \x20 desk.say line loud=loud\n\
                      \x20 set seen += double(limit, by=3)\n\
                      \x20 lib.tag \"x\" deep=lib.root(limit, by=lib.main) as line\n\
                      \x20 for name in [line] { greet name loud=true }\n\
                      \x20 set line = name\n\
                      }\n";
        let host = host();
        let found = crate::check(source, &host);
        assert!(found.iter().all(|found| !found.is_error()), "{found:?}");
        let at = |word: &str, n: usize| nth(source, word, n);
        let given = |word: &str, n: usize| given_at(source, at(word, n));
        let here = |word: &str, n: usize| Some(GivenAt::Here(at(word, n)));
        // A name that an item gives, where it is given and where it is used.
        for (word, uses) in [("limit", 3), ("seen", 2), ("double", 2), ("greet", 2)] {
            for n in 0..uses {
                assert_eq!(given(word, n), here(word, 0), "{word} {n}");
            }
        }
        // A parameter in its head, in its body, and as the name of an argument.
        assert_eq!(given("n", 1), here("n", 0));
        assert_eq!(given("by", 1), here("by", 0));
        assert_eq!(given("by", 2), here("by", 0));
        // `loud` is a parameter of the action, an argument of an action of the host,
        // which no file gives, the parameter again, and an argument of the action.
        assert_eq!(given("loud", 0), here("loud", 0));
        assert_eq!(given("loud", 1), None);
        assert_eq!(given("loud", 2), here("loud", 0));
        assert_eq!(given("loud", 3), here("loud", 0));
        // The names of a file that is used: the name for the file is given here, and
        // what stands after it is given there.
        let file = at("lib", 1);
        for n in 1..4 {
            assert_eq!(given("lib", n), Some(GivenAt::Here(file)), "lib {n}");
        }
        let of_file = Some(GivenAt::Item { file });
        assert_eq!(given("tag", 0), of_file);
        assert_eq!(given("root", 0), of_file);
        assert_eq!(given("main", 0), of_file);
        let parameter = |word: &str| {
            let item = (at(word, 0), at(word, 0) + word.len() as u32);
            Some(GivenAt::Parameter { file, item })
        };
        assert_eq!(given("deep", 0), parameter("tag"));
        assert_eq!(given("by", 3), parameter("root"));
        // A name that is given again is another name from there on: `line` after
        // `as`, and `name` inside the loop only.
        assert_eq!(given("line", 1), here("line", 0));
        assert_eq!(given("line", 2), here("line", 2));
        assert_eq!(given("line", 3), here("line", 2));
        assert_eq!(given("line", 4), here("line", 2));
        assert_eq!(given("name", 1), here("name", 0));
        assert_eq!(given("name", 3), here("name", 2));
        assert_eq!(given("name", 4), here("name", 0));
        // What the host and the language have is given by no file, and a field
        // neither.
        let source = "action a(p) {\n  desk.say f\"{desk.now} {len(p)} {p.size}\"\n}\n";
        for word in ["desk", "len", "size"] {
            assert_eq!(given_at(source, nth(source, word, 0)), None, "{word}");
        }
        // Where a file gives a name twice, the first is the name.
        let source = "fn f() = 1\nfn f() = 2\nlet a = f()\n";
        assert_eq!(
            given_at(source, nth(source, "f", 1)),
            Some(GivenAt::Here(nth(source, "f", 1)))
        );
        assert_eq!(
            given_at(source, nth(source, "f", 2)),
            Some(GivenAt::Here(nth(source, "f", 0)))
        );
    }

    #[test]
    fn an_item_has_where_its_name_and_its_parameters_are_written() {
        let source = "use \"a/lib.cotl\" as lib\nfn pick(xs, k = 1) = xs\nlet a = 1\non desk.knock => open()\n";
        let found = marks(source, &host());
        assert!(found.whole);
        let of = |bytes: (u32, u32)| &source[bytes.0 as usize..bytes.1 as usize];
        let named: Vec<_> = found.items.iter().map(|item| item.named.map(of)).collect();
        assert_eq!(named, [Some("lib"), Some("pick"), Some("a"), None]);
        let path = found.items[0].path.as_ref().expect("a path");
        assert_eq!(
            (path.0.as_str(), of(path.1)),
            ("a/lib.cotl", "\"a/lib.cotl\"")
        );
        let params: Vec<_> = found.items[1].params.iter().map(|at| of(*at)).collect();
        assert_eq!(params, ["xs", "k"]);
        assert!(found.items[2].params.is_empty() && found.items[2].path.is_none());
        // A text of which a part was given up is not whole.
        assert!(!marks("let a = = 1\nlet b = 2\n", &host()).whole);
    }

    /// Every word of a text without an error has one mark, and no two marks overlap.
    fn whole(source: &str, host: &Host) {
        let found = crate::check(source, host);
        assert!(
            found.iter().all(|found| !found.is_error()),
            "{found:?}\n{source}"
        );
        if let Err(why) = marks_checked(source, host) {
            panic!("{why}\n{source}");
        }
    }

    #[test]
    fn what_does_not_hold_of_the_marks_says_which_mark_or_word() {
        let apart = MarksError::Apart {
            what: What::Comment,
            bytes: (7, 3),
        };
        assert_eq!(
            apart.to_string(),
            "the mark Comment at bytes 7 to 3 is empty, shares a byte with the mark before it, or lies outside the text or inside a character"
        );
        let unmarked = MarksError::Unmarked {
            word: "count".to_owned(),
            at: 7,
        };
        assert_eq!(
            unmarked.to_string(),
            "the word `count` at byte 7 of a text without an error has no mark"
        );
    }

    #[test]
    fn each_word_of_a_text_without_an_error_has_one_mark() {
        let host = host();
        for source in [
            "place desk\nlet a = 1\n",
            "fn pick(xs: list, k: \"a\" | \"b\" = \"a\") {\n  let n = 0\n  for x in xs where x != none take 3 {\n    if x in [1, 2] and not (x == 2) { set n += 1 } else if x starts \"a\" { continue } else { break }\n  }\n  while n < 3 { set n = n + 1 }\n  return n\n}\n",
            "action run(cmd: list) {\n  desk.say \"x\" retry 2 wait 1s each c in cmd where c != \"\" take 2 concurrent 2 as said else pass\n  wait until any c in cmd where c == \"x\" up to 5s else { stop }\n  defer { desk.say \"bye\" }\n  let r = {a: 1, \"b\": 2, (\"c\"): 3}\n  let m = [c for c in cmd where c matches re\"x+\" take 1]\n  let v = (let t = 2\n    t * count c in cmd where c ends \"y\")\n  let w = if all c in cmd where c == \"\" then first c in cmd else none\n  let g = sort(cmd, by=c => len(c)) ?? []\n  set r.a = 2\n  set r[\"b\"] = 3\n  wait 1s\n  fail \"no\"\n}\n",
            "keep hits = 0\non desk.knock held 2m every 15m mode parallel 2 when event.at != none {\n  set hits += 1\n  return open(wide=false)\n}\non desk.knock mode single => open()\non desk.knock mode restart when true => {answer: \"open\"}\nexample {event: {at: 1}, hits: 2} gives []\nexample 1 + 1 given {env: \"x\"} gives 2\n",
        ] {
            whole(source, &host);
        }
    }

    #[test]
    fn a_name_of_a_family_is_shown_as_a_fact() {
        let source = "let a = desk.var.file\nlet b = desk.var.file.size\nlet c = desk.var\n";
        assert_eq!(
            of(source, "desk.var.file"),
            [(What::Fact, false), (What::Fact, false)]
        );
        // The family alone is no name.
        assert_eq!(of(source, "desk.var"), []);
        assert_eq!(of(source, "c"), [(What::Let, true)]);
    }

    #[test]
    fn a_name_that_is_nothing_has_no_mark_and_a_text_with_an_error_has_the_rest() {
        let source = "action a() {\n  nope.run 1\n  let x = missing + 1\n}\n";
        assert_eq!(of(source, "nope.run"), []);
        assert_eq!(of(source, "missing"), []);
        assert_eq!(of(source, "x"), [(What::Name, true)]);
        // A step that cannot be read has no marks for its names, and its words of the
        // language and its numbers have theirs. The steps and the items around it have
        // all of theirs.
        let source = "let take = 1\naction a() {\n  let x = 1\n  let y = = z\n  desk.say \"y\"\n}\nlet mode = take\n";
        assert!(crate::check(source, &host()).iter().any(Finding::is_error));
        assert_eq!(of(source, "x"), [(What::Name, true)]);
        assert_eq!(of(source, "y"), []);
        assert_eq!(of(source, "z"), []);
        assert_eq!(of(source, "let").len(), 4);
        assert_eq!(of(source, "desk.say"), [(What::ActionOfHost, false)]);
        assert_eq!(of(source, "\"y\""), [(What::Text, false)]);
        assert_eq!(of(source, "take"), [(What::Let, true), (What::Let, false)]);
        assert_eq!(of(source, "mode"), [(What::Let, true)]);
        let items = marks(source, &host()).items;
        let names: Vec<_> = items.iter().map(|item| item.name.clone()).collect();
        assert_eq!(
            names,
            [
                Some((What::Let, "take".to_owned())),
                Some((What::Action, "a".to_owned())),
                Some((What::Let, "mode".to_owned()))
            ]
        );
        // In a step that cannot be read, a word that the grammar would read as a name
        // by its place is not shown as a word of the language.
        let source = "fn f(p) {\n  desk.say p as first\n  mode = event.take + count\n  let x = = any y in p\n  return first\n}\n";
        assert!(crate::check(source, &host()).iter().any(Finding::is_error));
        assert_eq!(of(source, "as"), [(What::Word, false)]);
        assert_eq!(of(source, "first"), []);
        assert_eq!(of(source, "mode"), []);
        assert_eq!(of(source, "take"), []);
        assert_eq!(of(source, "count"), []);
        assert_eq!(of(source, "any"), [(What::Word, false)]);
        assert_eq!(of(source, "in"), [(What::Word, false)]);
        // A text with values holds no comment between its pieces.
        let source = "let a = f\"# {take} #\" # here\n";
        assert_eq!(of(source, "# here"), [(What::Comment, false)]);
        assert_eq!(
            shown(source)
                .iter()
                .filter(|(_, what, _)| *what == What::Comment)
                .count(),
            1
        );
        let nothing = Marks {
            whole: true,
            ..Marks::default()
        };
        assert_eq!(marks("", &host()), nothing);
    }
}

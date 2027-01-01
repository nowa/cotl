//! The one layout of a text (RFC 0021): what `cotl fmt` writes.
//!
//! The lines of a text are its author's: no line is joined to another, and none is
//! broken. Within them the layout is one: how far a line stands in, where a space
//! stands between two tokens, where an empty line stays, and how a line ends. What
//! stands in quotes and what stands in a comment is not touched. Of a text block that is its
//! value: the white space before its lines moves with the code around it.
//!
//! The tokens say most of it. A few marks are written in two ways, and the tree says
//! which stands where: a `{` opens a block or a record, a `-` is a sign or a
//! difference, a bracket begins a value or follows one, and a `=` gives a value to a
//! name or to an argument. The tree says, too, where a step and an item begin: a line
//! that begins neither goes on with the one above it.
//!
//! A text is written anew only where the grammar takes all of it, so the tree is whole.
//! No name is looked for: the layout needs no place, and reads no other file.

use std::fmt;

use crate::finding::{Finding, Level};
use crate::parse;
use crate::span::{Lines, Span};
use crate::token::block::begins_with_three;
use crate::token::{self, Kind, Lexed, Mark, Token};
use crate::tree::{
    Argument, Block, Body, Call, Case, DeclaredOf, Else, File, FunctionBody, Given, ItemKind, Key,
    Match, ModifierKind, Param, Place, Step, StepKind, Then, Value, ValueKind,
};
use crate::{CHECKS, FILE_LIMIT};

/// Why a text is not written anew.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum LayoutError {
    /// The grammar refuses the text: its errors, as [`crate::read_text`] gives them.
    Refused(Vec<Finding>),
    /// The layout of the text is over [`FILE_LIMIT`], the most that a file of the
    /// language holds: what would be written is a file that no reader takes. Lines
    /// that stand many levels in make a layout longer than its text.
    TooLong,
    /// What was written did not read as the text reads: a fault of this crate. The
    /// text is to be left as it is.
    Fault,
}

/// One line that says which of the three it is, with the first error of the grammar
/// and how many there are.
impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(errors) => match errors.as_slice() {
                [] => f.write_str("the grammar refuses the text"),
                [only] => write!(f, "the grammar refuses the text: {only}"),
                [first, ..] => write!(
                    f,
                    "the grammar refuses the text with {} errors, the first: {first}",
                    errors.len()
                ),
            },
            Self::TooLong => write!(
                f,
                "the layout of the text is over the limit of {FILE_LIMIT} bytes"
            ),
            Self::Fault => {
                f.write_str("what was written anew did not read as the text reads: a fault of cotl")
            }
        }
    }
}

impl std::error::Error for LayoutError {}

/// The spaces of one level.
const LEVEL: &str = "  ";

/// A text in the one layout of the language, with the tokens and the comments that it
/// has, on the lines on which it has them.
///
/// What is given back reads as the text reads: before it is given, its tokens and its
/// comments are held against those of the text. In a build that checks itself the two
/// trees are held against one another as well, as [`laid_out_checked`] does it.
pub fn laid_out(source: &str) -> Result<String, LayoutError> {
    if CHECKS {
        laid_out_checked(source)
    } else {
        written(source)
    }
}

/// Lays a text out as [`laid_out`] does, and checks itself in any build: the text and
/// what is written of it are read whole, and the two trees are the same but for where
/// their parts stand; what is written, laid out again, is itself. A difference ends
/// the program.
#[doc(hidden)]
pub fn laid_out_checked(source: &str) -> Result<String, LayoutError> {
    let anew = written(source)?;
    assert_eq!(
        shape(source),
        shape(&anew),
        "a text and its layout, as the reader takes them"
    );
    assert_eq!(
        written(&anew).as_deref(),
        Ok(&*anew),
        "a layout, laid out again"
    );
    Ok(anew)
}

/// What a reader makes of a text, without where its parts stand: the tree, the
/// comments above each item, and what was found.
pub(crate) fn shape(source: &str) -> (String, Vec<Vec<String>>, Vec<String>) {
    let parsed = parse::parse(source, FILE_LIMIT);
    let printed = format!("{:?}", parsed.file);
    // A span is printed as `Span { start: 1, end: 2 }`: each is left out.
    let mut tree = String::with_capacity(printed.len());
    let mut rest = &*printed;
    while let Some(at) = rest.find("Span { start: ") {
        tree.push_str(&rest[..at]);
        rest = &rest[at..];
        rest = &rest[rest.find('}').map_or(rest.len(), |end| end + 1)..];
    }
    tree.push_str(rest);
    let above = parsed.file.items.iter().map(|item| {
        let lines = item.comment.iter();
        lines
            .map(|line| line.of(source).trim_end().to_owned())
            .collect()
    });
    let found = parsed.findings.iter().map(|found| {
        format!(
            "{:?} {:?} {} {:?} {:?}",
            found.level, found.code, found.message, found.hint, found.fix
        )
    });
    (tree, above.collect(), found.collect())
}

/// A token, or a text with values as a whole: what stands between its `f"` and its
/// closing quote is written as it is.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Atom {
    kind: Kind,
    span: Span,
    first: bool,
}

/// The lines of a text block as they stand behind its margin. A line of nothing but white
/// space is an empty one.
struct BlockLines<'a> {
    /// The first quotes, with the `f` before them.
    quotes: &'a str,
    margin: usize,
    /// The lines that are left, where there are any.
    left: Option<&'a str>,
}

impl<'a> BlockLines<'a> {
    /// Of the text of an atom, where it is a text block.
    #[inline]
    fn of(text: &'a str) -> Option<Self> {
        let bytes = text.as_bytes();
        let behind = usize::from(bytes.first() == Some(&b'f'));
        let is_block =
            matches!(bytes.get(behind), Some(b'"' | b'\'')) && begins_with_three(&bytes[behind..]);
        if is_block {
            Self::of_block(text, behind + 3)
        } else {
            None
        }
    }

    /// Of a text block, with so many bytes up to the end of its first quotes.
    #[inline(never)]
    fn of_block(text: &'a str, quotes: usize) -> Option<Self> {
        // The line of the first quotes holds nothing else, and that of the last ones has the
        // margin before them.
        let (_, lines) = text.split_once('\n')?;
        let (left, last) = match lines.rsplit_once('\n') {
            Some((lines, last)) => (Some(lines), last),
            None => (None, lines),
        };
        Some(Self {
            quotes: &text[..quotes],
            margin: last.len() - 3,
            left,
        })
    }
}

impl<'a> Iterator for BlockLines<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<&'a str> {
        let left = self.left?;
        let (line, left) = match left.split_once('\n') {
            Some((line, left)) => (line, Some(left)),
            None => (left, None),
        };
        self.left = left;
        let line = line.strip_suffix('\r').unwrap_or(line);
        let is_empty = line.bytes().all(|byte| matches!(byte, b' ' | b'\t'));
        Some(if is_empty { "" } else { &line[self.margin..] })
    }
}

fn atoms(tokens: &[Token]) -> Vec<Atom> {
    let mut atoms = Vec::with_capacity(tokens.len());
    // The text with values that is open: where it begins, whether it begins its line,
    // and how many more are open inside it.
    let mut open: Option<(u32, bool, u32)> = None;
    for token in tokens {
        match (token.kind, &mut open) {
            (Kind::TextOpen, None) => open = Some((token.span.start, token.first, 0)),
            (Kind::TextOpen, Some((_, _, inside))) => *inside += 1,
            (Kind::TextClose, Some((start, first, 0))) => {
                let span = Span {
                    start: *start,
                    end: token.span.end,
                };
                atoms.push(Atom {
                    kind: Kind::TextOpen,
                    span,
                    first: *first,
                });
                open = None;
            }
            (Kind::TextClose, Some((_, _, inside))) => *inside -= 1,
            (_, Some(_)) => {}
            (kind, None) => atoms.push(Atom {
                kind,
                span: token.span,
                first: token.first,
            }),
        }
    }
    atoms
}

/// The comment of a part of a line that holds no token: from its `#`, without the
/// spaces at its end.
fn comment(part: &str) -> Option<&str> {
    let comment = &part[part.find('#')?..];
    Some(comment.trim_end_matches([' ', '\t', '\r']))
}

/// The comments of a text: each with the number of the atom that follows it, and
/// whether it stands on a line of its own.
fn comments<'a>(source: &'a str, atoms: &[Atom]) -> Vec<(usize, bool, &'a str)> {
    let mut found = Vec::new();
    let mut at = 0;
    for (number, atom) in atoms.iter().enumerate() {
        let gap = source.get(at..atom.span.start as usize).unwrap_or("");
        for (line, part) in gap.split('\n').enumerate() {
            if let Some(comment) = comment(part) {
                found.push((number, line > 0 || number == 0, comment));
            }
        }
        at = atom.span.end as usize;
    }
    found
}

/// Every byte of a text that is no space, no tab and no end of a line, with whether it
/// is the first such byte of its line. A layout changes nothing of that: it holds
/// without a reader, so a reader that left a character out of its tokens is seen.
fn dense(text: &str) -> impl Iterator<Item = (u8, bool)> + '_ {
    let mut first = true;
    text.bytes().filter_map(move |byte| match byte {
        b' ' | b'\t' | b'\r' => None,
        b'\n' => {
            first = true;
            None
        }
        _ => Some((byte, std::mem::take(&mut first))),
    })
}

/// Whether both are a text block with the same lines behind its margin. That their quotes
/// are the same is held by [`dense`], as of all that is no white space.
#[cold]
fn has_its_lines(one: &str, other: &str) -> bool {
    (BlockLines::of(one).zip(BlockLines::of(other))).is_some_and(|(one, other)| one.eq(other))
}

/// Whether what was written has the tokens and the comments of the text, each as it
/// is written there, and the same ones at the head of a line; and whether, read as
/// characters alone, it has what the text has on each line. A first line `#!…`, which
/// the system reads, stays the head of the text. The mark that some editors put at
/// the head of a file of UTF-8 is there in both or in neither, and is no part of the
/// first line: the empty lines behind it go as at the head of any text, and what
/// follows them is then the head of a line as it was. `of` is the text as its tokens.
fn reads_alike(source: &str, of: &Lexed, anew: &str) -> bool {
    let marks = (
        source.strip_prefix('\u{feff}'),
        anew.strip_prefix('\u{feff}'),
    );
    let (bare, bare_anew) = match marks {
        (Some(bare), Some(bare_anew)) => (bare, bare_anew),
        (None, None) => (source, anew),
        _ => return false,
    };
    if !dense(bare).eq(dense(bare_anew)) || (bare.starts_with("#!") && !bare_anew.starts_with("#!"))
    {
        return false;
    }
    let to = token::lex(anew);
    let (atoms_of, atoms_to) = (atoms(&of.tokens), atoms(&to.tokens));
    // Each is written as it was. What stands in a text is a part of it.
    let same = |(one, other): (&Atom, &Atom)| {
        one.kind == other.kind && one.first == other.first && {
            let (one, other) = (one.span.of(source), other.span.of(anew));
            one == other || has_its_lines(one, other)
        }
    };
    of.tokens.len() == to.tokens.len()
        && atoms_of.len() == atoms_to.len()
        && atoms_of.iter().zip(&atoms_to).all(same)
        && of.texts == to.texts
        && comments(source, &atoms_of) == comments(anew, &atoms_to)
}

/// What the tree says of the marks that are written in two ways, each as the places
/// at which such a mark stands, in the order of the text.
#[derive(Default)]
struct Roles {
    /// Where a value begins with `-`, `(` or `[`.
    values: Vec<u32>,
    /// The `{` and the `}` of each block.
    blocks: Vec<u32>,
    /// The `{` and the `}` of each declared record.
    declared: Vec<u32>,
    /// The names of the arguments that are given by their names.
    named: Vec<u32>,
    /// Where an item and a step begin.
    begun: Vec<u32>,
    /// Where a part of what stands in a bracket of a value begins that no comma parts from
    /// the one before it: the `for`, the `where` and the `take` of a list that is made, a
    /// `let` at the head of a value, and the value after those.
    parts: Vec<u32>,
    /// Where stands what follows the word of such a part.
    heads: Vec<u32>,
}

impl Roles {
    fn of(source: &str, file: &File) -> Self {
        let mut roles = Self::default();
        let mut walk = Walk {
            bytes: source.as_bytes(),
            roles: &mut roles,
        };
        walk.file(file);
        for places in [
            &mut roles.values,
            &mut roles.blocks,
            &mut roles.declared,
            &mut roles.named,
            &mut roles.begun,
            &mut roles.parts,
            &mut roles.heads,
        ] {
            places.sort();
            places.dedup();
        }
        roles
    }

    /// The tree says where a value stands, and not where the word before it does.
    fn find_words(&mut self, atoms: &[Atom]) {
        if self.heads.is_empty() {
            return;
        }
        for head in &self.heads {
            let at = atoms.partition_point(|atom| atom.span.start < *head);
            if let Some(word) = at.checked_sub(1) {
                self.parts.push(atoms[word].span.start);
            }
        }
        self.parts.sort();
    }

    /// Whether an atom begins an element, a field, an argument, a parameter or another
    /// part of the bracket of a value in which it stands.
    fn begins_part(&self, before: Option<Atom>, atom: Atom) -> bool {
        before.is_some_and(|before| opens(before) || mark(before) == Some(Mark::Comma))
            || self.parts.binary_search(&atom.span.start).is_ok()
    }

    fn begins_value(&self, atom: Atom) -> bool {
        self.values.binary_search(&atom.span.start).is_ok()
    }

    fn is_of_block(&self, atom: Atom) -> bool {
        self.blocks.binary_search(&atom.span.start).is_ok()
    }

    /// Whether it is the `{` or the `}` of a block or of a declared record, which hold what
    /// stands in them with a space.
    fn is_apart(&self, atom: Atom) -> bool {
        self.is_of_block(atom) || self.declared.binary_search(&atom.span.start).is_ok()
    }

    fn names_argument(&self, atom: Atom) -> bool {
        self.named.binary_search(&atom.span.start).is_ok()
    }

    fn begins_step(&self, atom: Atom) -> bool {
        self.begun.binary_search(&atom.span.start).is_ok()
    }
}

/// The walk of a tree that fills [`Roles`]. The tree is no deeper than the language
/// lets brackets stand inside one another, so the walk calls itself.
struct Walk<'a> {
    bytes: &'a [u8],
    roles: &'a mut Roles,
}

impl Walk<'_> {
    fn file(&mut self, file: &File) {
        for item in &file.items {
            self.roles.begun.push(item.span.start);
            match &item.kind {
                ItemKind::Place(_) => {}
                ItemKind::Record(declared) => {
                    // The type of a list stands as a value does: apart from the `=`.
                    let of_list = declared.list().map(|(_, span)| span.start);
                    self.roles.values.extend(of_list);
                    let DeclaredOf::Fields(Span { start, end }, fields) = &declared.of else {
                        continue;
                    };
                    self.roles.declared.extend([*start, end.saturating_sub(1)]);
                    for field in fields {
                        self.values(&field.default);
                    }
                }
                // The list after `only` stands as a value does: apart from the word.
                ItemKind::Use { only, .. } => {
                    self.roles
                        .values
                        .extend(only.as_ref().map(|only| only.span.start));
                }
                ItemKind::Let { value, .. } | ItemKind::Keep { value, .. } => self.value(value),
                ItemKind::Function(function) => {
                    self.params(&function.params);
                    match &function.body {
                        FunctionBody::Value(body) => self.body(body),
                        FunctionBody::Steps(block) => self.block(block),
                    }
                }
                ItemKind::Action(action) => {
                    self.params(&action.params);
                    self.block(&action.block);
                }
                ItemKind::Rule(rule) => {
                    for trigger in &rule.triggers {
                        self.values(&trigger.asked);
                    }
                    for modifier in &rule.modifiers {
                        match &modifier.kind {
                            ModifierKind::Held(value) | ModifierKind::Every(value) => {
                                self.value(value);
                            }
                            ModifierKind::Mode(_) => {}
                        }
                    }
                    self.values(&rule.when);
                    match &rule.then {
                        Then::Steps(block) => self.block(block),
                        Then::Value(value) => self.value(value),
                    }
                }
                ItemKind::Example(example) => {
                    self.value(&example.value);
                    self.values(&example.given);
                    self.values(&example.wanted);
                    self.values(&example.keeps);
                }
            }
        }
    }

    fn params(&mut self, params: &[Param]) {
        for param in params {
            self.values(&param.default);
        }
    }

    fn block(&mut self, block: &Block) {
        self.roles.blocks.push(block.span.start);
        self.roles.blocks.push(block.span.end.saturating_sub(1));
        for step in &block.steps {
            self.step(step);
        }
    }

    fn otherwise(&mut self, otherwise: &Option<Else>) {
        if let Some(Else::Steps(block)) = otherwise {
            self.block(block);
        }
    }

    fn step(&mut self, step: &Step) {
        self.roles.begun.push(step.span.start);
        match &step.kind {
            StepKind::Call(call) => self.call(call),
            StepKind::Let { value, .. }
            | StepKind::Wait(value)
            | StepKind::Return(value)
            | StepKind::Fail(value) => self.value(value),
            StepKind::Set { places, value, .. } => {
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
            StepKind::Match(of) => self.matched(of, |walk, then| match then {
                Else::Pass(_) => {}
                Else::Steps(block) => walk.block(block),
            }),
            StepKind::For {
                list,
                filter,
                take,
                block,
                ..
            } => {
                self.value(list);
                self.values(filter);
                self.values(take);
                self.block(block);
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
                self.otherwise(otherwise);
            }
            StepKind::Defer(block) => self.block(block),
            StepKind::Stop | StepKind::Break | StepKind::Continue => {}
        }
    }

    fn call(&mut self, call: &Call) {
        self.values(&call.main);
        for value in &call.unnamed {
            self.value(value);
        }
        for (name, value) in &call.arguments {
            self.roles.named.push(name.span.start);
            self.value(value);
        }
        if let Some(retry) = &call.retry {
            self.value(&retry.times);
            self.values(&retry.wait);
        }
        if let Some(each) = &call.each {
            self.value(&each.list);
            self.values(&each.filter);
            self.values(&each.take);
            self.values(&each.most);
        }
        self.otherwise(&call.otherwise);
    }

    fn body(&mut self, body: &Body) {
        for (name, value) in &body.lets {
            self.roles.heads.push(name.span.start);
            self.value(value);
        }
        if !body.lets.is_empty() {
            self.roles.parts.push(body.value.span.start);
        }
        self.value(&body.value);
    }

    fn places(&mut self, places: &[Place]) {
        for place in places {
            if let Place::At(value) = place {
                self.value(value);
            }
        }
    }

    fn values(&mut self, value: &Option<Value>) {
        if let Some(value) = value {
            self.value(value);
        }
    }

    fn value(&mut self, value: &Value) {
        if let Some(b'-' | b'(' | b'[') = self.bytes.get(value.span.start as usize) {
            self.roles.values.push(value.span.start);
        }
        match &value.kind {
            ValueKind::None
            | ValueKind::Bool(_)
            | ValueKind::Int(_)
            | ValueKind::Num(_)
            | ValueKind::Duration(_)
            | ValueKind::Text { .. }
            // The spaces between its bytes are its author's.
            | ValueKind::Bytes(_)
            | ValueKind::Pattern(_)
            | ValueKind::Name(_)
            // A text with values is written as it is, with the values in it.
            | ValueKind::TextWith(_) => {}
            ValueKind::Call { arguments, .. } => {
                for Argument { name, value } in arguments {
                    if let Some(name) = name {
                        self.roles.named.push(name.span.start);
                    }
                    match value {
                        Given::Value(value) | Given::Function { value, .. } => self.value(value),
                    }
                }
            }
            ValueKind::List(values)
            | ValueKind::Default(values)
            | ValueKind::And(values)
            | ValueKind::Or(values) => {
                for value in values {
                    self.value(value);
                }
            }
            ValueKind::Build(build) => {
                self.roles.heads.push(build.name.span.start);
                let after = [&build.filter, &build.take].into_iter().flatten();
                self.roles.heads.extend(after.map(|value| value.span.start));
                self.values(&build.key);
                self.value(&build.value);
                self.value(&build.list);
                self.values(&build.filter);
                self.values(&build.take);
            }
            ValueKind::Record(fields) => {
                for field in fields {
                    if let Key::Computed(key) | Key::Use(key) = &field.key {
                        self.value(key);
                    }
                    self.value(&field.value);
                }
            }
            ValueKind::Search(search) => {
                self.value(&search.list);
                self.values(&search.filter);
            }
            ValueKind::Body(body) => self.body(body),
            ValueKind::Piece { base, places } => {
                self.value(base);
                self.places(places);
            }
            ValueKind::Negative(value) | ValueKind::Fails(value) | ValueKind::Not { value, .. } => {
                self.value(value);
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
                for (test, value) in arms {
                    self.value(test);
                    self.value(value);
                }
                self.value(otherwise);
            }
            ValueKind::Match(of) => self.matched(of, Self::value),
        }
    }

    /// The parts of a `match` stand as the steps of a block do.
    fn matched<T>(&mut self, of: &Match<T>, then: impl Fn(&mut Self, &T)) {
        self.value(&of.of);
        let Span { start, end } = of.braces;
        self.roles.blocks.extend([start, end.saturating_sub(1)]);
        for part in &of.parts {
            self.roles.begun.push(part.head.start);
            then(self, &part.then);
        }
        for case in of.cases() {
            if let Case::Written(value) = case {
                self.value(value);
            }
        }
    }
}

const fn mark(atom: Atom) -> Option<Mark> {
    match atom.kind {
        Kind::Mark(mark) => Some(mark),
        _ => None,
    }
}

const fn opens(atom: Atom) -> bool {
    matches!(
        mark(atom),
        Some(Mark::RoundOpen | Mark::SquareOpen | Mark::CurlyOpen)
    )
}

const fn closes(atom: Atom) -> bool {
    matches!(
        mark(atom),
        Some(Mark::RoundClose | Mark::SquareClose | Mark::CurlyClose)
    )
}

struct Writer<'a> {
    source: &'a str,
    roles: Roles,
    out: String,
    /// How a line ends: as the first line of the text does.
    end: &'static str,
    /// The brackets that are open.
    open: Vec<Open>,
    /// The level of the line that is being written.
    level: u32,
    /// The level of the line of the bracket that was closed last.
    closed: u32,
    /// Whether the token before is the `=` of an argument that is given by its name.
    named: bool,
    /// Whether the token before is a `-` that is a sign.
    sign: bool,
    /// Whether an empty line of the text waits to be written.
    empty: bool,
}

/// A bracket that is open.
#[derive(Clone, Copy)]
struct Open {
    of_block: bool,
    /// The level of the line on which it was opened. What stands inside is one level in
    /// from that line, and the bracket that closes stands as the line does.
    level: u32,
    /// Of a bracket of a value, the level of the line on which the last element, or other
    /// part of what it holds, begins. A line that goes on with it is one level in from
    /// that one.
    part: u32,
}

impl Writer<'_> {
    /// The level of a line that begins with this atom, after the one before.
    fn stands(&self, before: Option<Atom>, next: Atom) -> u32 {
        let top = self.open.last().copied();
        if closes(next) {
            return top.map_or(0, |open| open.level);
        }
        if let Some(open) = top
            && !open.of_block
        {
            let parts = matches!(mark(next), Some(Mark::Comma | Mark::Semicolon));
            let goes_on = !parts && !self.roles.begins_part(before, next);
            return if goes_on { open.part } else { open.level } + 1;
        }
        let step = top.map_or(0, |open| open.level + 1);
        let after_block =
            before.is_some_and(|before| closes(before) && self.roles.is_of_block(before));
        // A `;` at the head of a line ends the step above it, and goes on with none.
        let ends_step = mark(next) == Some(Mark::Semicolon);
        let begins = self.roles.begins_step(next) || self.roles.is_of_block(next);
        if next.kind == Kind::End || begins || ends_step {
            step
        } else if after_block && next.span.of(self.source) == "else" {
            self.closed
        } else {
            // The line goes on with the step above it.
            step + 1
        }
    }

    /// Whether no space stands between two atoms of a line.
    fn joined(&self, before: Atom, next: Atom) -> bool {
        use Mark::{
            Colon, Comma, CurlyClose, CurlyOpen, Dot, Is, Minus, RoundClose, RoundOpen, Semicolon,
            SquareClose, SquareOpen,
        };
        let (left, right) = (mark(before), mark(next));
        match (left, right) {
            (_, Some(Comma | Semicolon | Colon | Dot)) | (Some(Dot), _) => true,
            (_, Some(RoundClose | SquareClose)) => true,
            // A record holds its fields closely, and a block its steps with a space, as a
            // declared record does its fields; a block that holds nothing is `{}`.
            (_, Some(CurlyClose)) => !self.roles.is_apart(next) || left == Some(CurlyOpen),
            (Some(Comma | Semicolon | Colon), _) => false,
            (Some(RoundOpen | SquareOpen), _) => true,
            (Some(CurlyOpen), _) => !self.roles.is_apart(before),
            (Some(Minus), _) if self.sign => true,
            (Some(Is), _) if self.named => true,
            (_, Some(Is)) => self.roles.names_argument(before),
            // The brackets after a value: those of a call, and those of a place.
            (_, Some(RoundOpen)) => before.kind == Kind::Word && !self.roles.begins_value(next),
            (_, Some(SquareOpen)) => !self.roles.begins_value(next),
            _ => false,
        }
    }

    /// A comment on a line of its own, at a level.
    fn comment_line(&mut self, level: u32, comment: &str) {
        if std::mem::take(&mut self.empty) {
            self.out.push_str(self.end);
        }
        self.margin(level);
        self.out.push_str(comment);
        self.out.push_str(self.end);
    }

    /// What stands between two atoms: the space or the end of the line, the comments,
    /// and the empty lines that stay. It says whether the next atom begins a line.
    fn between(&mut self, before: Option<Atom>, gap: &str, next: Atom) -> bool {
        let mut parts = gap.split('\n');
        if before.is_some()
            && let Some(comment) = parts.next().and_then(comment)
        {
            self.out.push(' ');
            self.out.push_str(comment);
        }
        // The lines of the gap after the line of the atom before. The last of them is
        // the head of the line of the next atom, and holds a comment only where the
        // text ends with one.
        let parts: Vec<&str> = parts.collect();
        if parts.is_empty() {
            return false;
        }
        if before.is_some() {
            self.out.push_str(self.end);
        }
        // A comment stands as the line of code after it will; before a bracket that
        // closes, as what the bracket holds.
        let level = self.stands(before, next) + u32::from(closes(next));
        // No empty line stays at the head of the text, nor after a bracket that opens.
        let mut after_open = before.is_none_or(opens);
        // Whether an empty line was left out at the head of the text.
        let mut left_out = false;
        for (number, part) in parts.iter().enumerate() {
            if let Some(comment) = comment(part) {
                // A comment `#!…` on the first line says what runs the file, and is no
                // part of what describes an item: one that stands lower stays lower.
                self.empty |= left_out && comment.starts_with("#!");
                self.comment_line(level, comment);
                (after_open, left_out) = (false, false);
            } else if number + 1 == parts.len() {
            } else if after_open {
                left_out = before.is_none();
            } else {
                self.empty = true;
            }
        }
        // Nor does one stay before a bracket that closes, or at the end of the text.
        if closes(next) || next.kind == Kind::End {
            self.empty = false;
        }
        true
    }

    /// A text block whose margin is that of a level. Its lines stay what they are behind it.
    #[inline(never)]
    fn block(&mut self, block: BlockLines<'_>, level: u32) {
        let quotes = block.quotes;
        self.out.push_str(quotes);
        self.out.push_str(self.end);
        for line in block {
            if !line.is_empty() {
                self.margin(level);
                self.out.push_str(line);
            }
            self.out.push_str(self.end);
            // What is written is told of as too long then, and nothing more of it is held.
            if self.out.len() > FILE_LIMIT {
                return;
            }
        }
        self.margin(level);
        self.out.push_str(quotes.trim_start_matches('f'));
    }

    fn margin(&mut self, level: u32) {
        for _ in 0..level {
            self.out.push_str(LEVEL);
        }
    }

    fn atom(&mut self, before: Option<Atom>, begins: bool, atom: Atom) {
        if begins {
            if std::mem::take(&mut self.empty) {
                self.out.push_str(self.end);
            }
            self.level = self.stands(before, atom);
            self.margin(self.level);
        } else if let Some(before) = before
            && !self.joined(before, atom)
        {
            self.out.push(' ');
        }
        self.named = mark(atom) == Some(Mark::Is)
            && before.is_some_and(|before| self.roles.names_argument(before));
        // A `-` at which a value begins is a sign. So is one after a mark that ends no
        // value: the tree gives a value in round brackets the place of its brackets,
        // and the sign that stands first in them begins nothing there.
        self.sign = mark(atom) == Some(Mark::Minus)
            && (self.roles.begins_value(atom)
                || before.is_some_and(|before| mark(before).is_some() && !closes(before)));
        let (line, text) = (self.level, atom.span.of(self.source));
        if matches!(atom.kind, Kind::Text(_) | Kind::TextOpen)
            && let Some(block) = BlockLines::of(text)
        {
            // What follows stands on the line of the last quotes, which has the margin.
            self.level += u32::from(!begins);
            self.block(block, self.level);
        } else {
            self.out.push_str(text);
        }
        if let Some(open) = self.open.last_mut()
            && !open.of_block
            && self.roles.begins_part(before, atom)
        {
            open.part = line;
        }
        if opens(atom) {
            self.open.push(Open {
                of_block: self.roles.is_of_block(atom),
                level: self.level,
                part: self.level,
            });
        } else if closes(atom) {
            self.closed = self.open.pop().map_or(0, |open| open.level);
        }
    }
}

/// How the lines of a text end: as the first of them that ends outside a text in
/// quotes. The ends of lines inside such a text are a part of what it says, and are
/// written as they are. The text is read from `from` on.
fn line_end(source: &str, from: usize, atoms: &[Atom]) -> &'static str {
    let mut at = from;
    for atom in atoms {
        let gap = source.get(at..atom.span.start as usize).unwrap_or("");
        if let Some(feed) = gap.find('\n') {
            let returns = gap[..feed].ends_with('\r');
            return if returns { "\r\n" } else { "\n" };
        }
        at = atom.span.end as usize;
    }
    "\n"
}

fn written(source: &str) -> Result<String, LayoutError> {
    let parsed = parse::parse(source, FILE_LIMIT);
    let is_error = |found: &crate::finding::Found| found.level == Level::Error;
    if !parsed.whole || parsed.findings.iter().any(is_error) {
        let lines = Lines::new(source);
        let errors = parsed.findings.into_iter().filter(is_error);
        return Err(LayoutError::Refused(
            errors.map(|found| found.place(&lines)).collect(),
        ));
    }
    // The tree is read for its marks and let go: it is a large part of what a
    // reading holds, and what follows is done on the tokens.
    let mut roles = Roles::of(source, &parsed.file);
    drop(parsed);
    let lexed = token::lex(source);
    let atoms = atoms(&lexed.tokens);
    roles.find_words(&atoms);
    // The mark that some editors put at the head of a file of UTF-8 stays there.
    let mark = if source.starts_with('\u{feff}') {
        '\u{feff}'.len_utf8()
    } else {
        0
    };
    let end = line_end(source, mark, &atoms);
    let mut writer = Writer {
        source,
        roles,
        out: String::with_capacity(source.len() + source.len() / 8),
        end,
        open: Vec::new(),
        level: 0,
        closed: 0,
        named: false,
        sign: false,
        empty: false,
    };
    writer.out.push_str(&source[..mark]);
    let (mut at, mut before) = (mark, None);
    for atom in atoms {
        let gap = source.get(at..atom.span.start as usize).unwrap_or("");
        let begins = writer.between(before, gap, atom) || before.is_none();
        if atom.kind == Kind::End {
            // The last line ends as every line does.
            if !begins {
                writer.out.push_str(end);
            }
            break;
        }
        writer.atom(before, begins, atom);
        // A layout that no reader takes is written no further: what is held stays
        // within the limit, one line more at the most.
        if writer.out.len() > FILE_LIMIT {
            return Err(LayoutError::TooLong);
        }
        (at, before) = (atom.span.end as usize, Some(atom));
    }
    let anew = writer.out;
    // The end of the last line, and a comment behind the last token, are written
    // after the last look at the length.
    if anew.len() > FILE_LIMIT {
        return Err(LayoutError::TooLong);
    }
    if reads_alike(source, &lexed, &anew) {
        Ok(anew)
    } else {
        Err(LayoutError::Fault)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The layout of a text that the grammar takes. The tree of what is written is
    /// held against the tree of the text, and what is written is laid out again: see
    /// [`laid_out_checked`].
    fn anew(source: &str) -> String {
        match laid_out_checked(source) {
            Ok(anew) => anew,
            Err(why) => panic!("{source}\n{why:#?}"),
        }
    }

    fn reads_alike(source: &str, anew: &str) -> bool {
        super::reads_alike(source, &token::lex(source), anew)
    }

    #[test]
    fn a_text_that_was_written_carelessly_has_the_one_layout() {
        let source = concat!(
            "use   \"lib.cotl\"   as lib\n",
            "use \"b.cotl\" as b only[ \"out.*\" ,\"file.read\"]\n",
            "use \"c.cotl\" as c only  [ ]\n",
            "let   x=1+2*-3\n",
            "let z = {a:1,\"b\" : [ ] , (x) :2}\n",
            "fn f( a , b:int=3 , kind : \"a\"|\"b\"=\"a\" )=a+b\n",
            "fn g(xs) {\n",
            "  let n=0\n",
            "        for x in xs where x>0 take 2 {\tset n+=x ; set n = n- -x }\n",
            "  return   xs [ 0 ] . name ?? lib . first( xs ,by = x=>x . n )\n",
            "}\n",
            "action main( under = \".\" ) {\n",
            "  if under==\"\" { stop }\n",
            "  out.print(1)\n",
            "  countdown n-1\n",
            "  countdown -1\n",
            "  defer {  }\n",
            "}\n",
            "example f(1,b=2) given {  } gives 3\n",
            "on clock.every 5s,clock.at \"08:00\" held 2s mode queue 3 when not quiet=>allow( )\n",
        );
        let wanted = concat!(
            "use \"lib.cotl\" as lib\n",
            "use \"b.cotl\" as b only [\"out.*\", \"file.read\"]\n",
            "use \"c.cotl\" as c only []\n",
            "let x = 1 + 2 * -3\n",
            "let z = {a: 1, \"b\": [], (x): 2}\n",
            "fn f(a, b: int = 3, kind: \"a\" | \"b\" = \"a\") = a + b\n",
            "fn g(xs) {\n",
            "  let n = 0\n",
            "  for x in xs where x > 0 take 2 { set n += x; set n = n - -x }\n",
            "  return xs[0].name ?? lib.first(xs, by=x => x.n)\n",
            "}\n",
            "action main(under = \".\") {\n",
            "  if under == \"\" { stop }\n",
            "  out.print (1)\n",
            "  countdown n - 1\n",
            "  countdown -1\n",
            "  defer {}\n",
            "}\n",
            "example f(1, b=2) given {} gives 3\n",
            "on clock.every 5s, clock.at \"08:00\" held 2s mode queue 3 when not quiet => allow()\n",
        );
        assert_eq!(anew(source), wanted);
    }

    /// A declared record holds its fields with a space, as a block does its steps, and a
    /// record that is a value holds them closely.
    #[test]
    fn a_declared_record_has_the_one_layout() {
        let source = concat!(
            "record   a{b:int=- 1 ,\"c d\" : [ [ int ] ]=[ ] , e:\"x\"|\"y\"}\n",
            "record b { w : lib . window,\n",
            "r:record={ x:1 }, # last\n",
            "      # above\n",
            "   n : [  \"x\" | \"y\" ],\n",
            "      }\n",
            "fn f( x:[a],y : lib.window )=a( { b:1 } )\n",
        );
        let wanted = concat!(
            "record a { b: int = -1, \"c d\": [[int]] = [], e: \"x\" | \"y\" }\n",
            "record b { w: lib.window,\n",
            "  r: record = {x: 1}, # last\n",
            "  # above\n",
            "  n: [\"x\" | \"y\"],\n",
            "}\n",
            "fn f(x: [a], y: lib.window) = a({b: 1})\n",
        );
        assert_eq!(anew(source), wanted);
    }

    /// What is one of several records is written as a value is: the bars with a space on
    /// each side, and a line that goes on one level in.
    #[test]
    fn one_of_several_records_has_the_one_layout() {
        let source = concat!(
            "record   change=added|lib . removed   |renamed\n",
            "record a =\n",
            "  added |  # One.\n",
            "  removed\n",
            "record b = added\n",
            "      # Of the next.\n",
            "| removed\n",
            "record  added{kind:\"added\"}\n",
            "record removed {kind:\"removed\"}\n",
            "record renamed {kind:\"renamed\"}\n",
        );
        let wanted = concat!(
            "record change = added | lib.removed | renamed\n",
            "record a =\n",
            "  added | # One.\n",
            "  removed\n",
            "record b = added\n",
            "  # Of the next.\n",
            "  | removed\n",
            "record added { kind: \"added\" }\n",
            "record removed { kind: \"removed\" }\n",
            "record renamed { kind: \"renamed\" }\n",
        );
        assert_eq!(anew(source), wanted);
    }

    /// The type of a list stands apart from the `=`, and closely in its brackets.
    #[test]
    fn a_declared_list_has_the_one_layout() {
        let source = concat!(
            "record   a=[ b ]\n",
            "record b =[[ lib . row ]]# how many\n",
            "record c = [\"x\"|\"y\"]\n",
            "record d =\n",
            "  [\n",
            "int\n",
            "]\n",
        );
        let wanted = concat!(
            "record a = [b]\n",
            "record b = [[lib.row]] # how many\n",
            "record c = [\"x\" | \"y\"]\n",
            "record d =\n",
            "  [\n",
            "    int\n",
            "  ]\n",
        );
        assert_eq!(anew(source), wanted);
    }

    /// The parts of a `match` stand as the steps of a block do, wherever the `match` stands:
    /// each begins a line of its own level, and what goes on with one is a level further in.
    #[test]
    fn the_parts_of_a_match_have_the_one_layout() {
        let source = concat!(
            "fn f( c )=match   c{one=>1 ;two|lib . three=>- 2;\"x\"|-1=>{a:1};else=>[ 3 ]}\n",
            "fn g(c) = [match c {\n",
            "one => 1 # One.\n",
            "      # Of the next.\n",
            "    two\n",
            "| three =>\n",
            "c.x\n",
            "  else => [ 1,\n",
            "2 ]\n",
            "   }, 4]\n",
            "action main( ) {\n",
            "match c {\n",
            "one pass\n",
            "    two{ stop }\n",
            "\n",
            "\n",
            "else {\n",
            "match d { }\n",
            "}\n",
            "}\n",
            "match(c)\n",
            "}\n",
        );
        let wanted = concat!(
            "fn f(c) = match c { one => 1; two | lib.three => -2; \"x\" | -1 => {a: 1}; else => [3] }\n",
            "fn g(c) = [match c {\n",
            "  one => 1 # One.\n",
            "  # Of the next.\n",
            "  two\n",
            "    | three =>\n",
            "    c.x\n",
            "  else => [1,\n",
            "    2]\n",
            "}, 4]\n",
            "action main() {\n",
            "  match c {\n",
            "    one pass\n",
            "    two { stop }\n",
            "\n",
            "    else {\n",
            "      match d {}\n",
            "    }\n",
            "  }\n",
            "  match (c)\n",
            "}\n",
        );
        assert_eq!(anew(source), wanted);
    }

    /// The lines are the author's, and how far each stands in is the layout's: a
    /// line that goes on with a step stands one level in from it, and what stands in
    /// brackets one level in from the line on which they were opened.
    #[test]
    fn a_line_stands_in_by_what_it_goes_on_with() {
        let source = concat!(
            "action main() {\n",
            "proc.run [\"make\",\n",
            "\"build\"] folder=\".\"\n",
            "retry 3 wait 1s\n",
            "as done\n",
            "else {\n",
            "out.error \"failed\"\n",
            "}\n",
            "if done.code == 0 {\n",
            "stop\n",
            "}\n",
            "else\n",
            "{\n",
            "out.print {\n",
            "a: [\n",
            "1\n",
            "]\n",
            "}\n",
            "}\n",
            "let n = 1 +\n",
            "2\n",
            "+ 3\n",
            "}\n",
            "on clock.every 5s when true and\n",
            "false {\n",
            "out.print \"now\"\n",
            "}\n",
            "fn f(x) =\n",
            "let y = x\n",
            "y + (\n",
            "let z = y\n",
            "z\n",
            ")\n",
        );
        let wanted = concat!(
            "action main() {\n",
            "  proc.run [\"make\",\n",
            "    \"build\"] folder=\".\"\n",
            "    retry 3 wait 1s\n",
            "    as done\n",
            "    else {\n",
            "      out.error \"failed\"\n",
            "    }\n",
            "  if done.code == 0 {\n",
            "    stop\n",
            "  }\n",
            "  else\n",
            "  {\n",
            "    out.print {\n",
            "      a: [\n",
            "        1\n",
            "      ]\n",
            "    }\n",
            "  }\n",
            "  let n = 1 +\n",
            "    2\n",
            "    + 3\n",
            "}\n",
            "on clock.every 5s when true and\n",
            "  false {\n",
            "    out.print \"now\"\n",
            "  }\n",
            "fn f(x) =\n",
            "  let y = x\n",
            "  y + (\n",
            "    let z = y\n",
            "    z\n",
            "  )\n",
        );
        assert_eq!(anew(source), wanted);
    }

    #[test]
    fn a_comment_stays_on_its_line_and_stands_as_the_code_after_it() {
        let source = concat!(
            "#!/usr/bin/env -S cotl run\n",
            "      # About main.   \n",
            "action main() {   #   opens\n",
            "# a step\n",
            "  out.print 1     # says 1\n",
            "        # the last of the block\n",
            "}\n",
            "let xs = [\n",
            "1, # one\n",
            "2\n",
            "# before the end\n",
            "]\n",
            "    # the end",
        );
        let wanted = concat!(
            "#!/usr/bin/env -S cotl run\n",
            "# About main.\n",
            "action main() { #   opens\n",
            "  # a step\n",
            "  out.print 1 # says 1\n",
            "  # the last of the block\n",
            "}\n",
            "let xs = [\n",
            "  1, # one\n",
            "  2\n",
            "  # before the end\n",
            "]\n",
            "# the end\n",
        );
        assert_eq!(anew(source), wanted);
    }

    #[test]
    fn one_empty_line_stays_where_several_stood_and_none_at_an_edge() {
        let source = concat!(
            "\n\n",
            "let a = 1\n",
            "\n\n\n",
            "action main() {\n",
            "\n",
            "  out.print a\n",
            "  \t \n",
            "  # between\n",
            "\n",
            "  out.print [\n",
            "\n",
            "    a\n",
            "\n",
            "  ]\n",
            "\n",
            "}\n",
            "\n\n",
        );
        let wanted = concat!(
            "let a = 1\n",
            "\n",
            "action main() {\n",
            "  out.print a\n",
            "\n",
            "  # between\n",
            "\n",
            "  out.print [\n",
            "    a\n",
            "  ]\n",
            "}\n",
        );
        assert_eq!(anew(source), wanted);
        assert_eq!(anew(""), "");
        assert_eq!(anew(" \n\t\n"), "");
        assert_eq!(anew("let a = 1"), "let a = 1\n");
    }

    /// A comment `#!…` on the first line says what runs the file, and the reader
    /// takes it for no part of what describes the item under it. One that stands
    /// lower is such a part, and stays lower.
    #[test]
    fn a_comment_that_is_no_first_line_does_not_become_one() {
        assert_eq!(anew("\n\n#!x\nlet a = 1\n"), "\n#!x\nlet a = 1\n");
        assert_eq!(anew("  #!x\nlet a = 1\n"), "#!x\nlet a = 1\n");
        assert_eq!(anew("\n\n# x\n#!y\nlet a = 1\n"), "# x\n#!y\nlet a = 1\n");
    }

    #[test]
    fn what_stands_in_quotes_is_not_touched() {
        let source = concat!(
            "let a = \"one\n",
            "    two  \n",
            "\"\n",
            "let b = f\"{ a+1 }  {{x}} { len( [1,2] ) }\"\n",
            "let c = 'a  #  b'   +   re\"a  +\"\n",
            "let d = f\"{a\n",
            "   # a comment in a value\n",
            "  +1}\"\n",
        );
        let wanted = concat!(
            "let a = \"one\n",
            "    two  \n",
            "\"\n",
            "let b = f\"{ a+1 }  {{x}} { len( [1,2] ) }\"\n",
            "let c = 'a  #  b' + re\"a  +\"\n",
            "let d = f\"{a\n",
            "   # a comment in a value\n",
            "  +1}\"\n",
        );
        assert_eq!(anew(source), wanted);
    }

    #[test]
    fn a_line_ends_as_the_first_line_of_the_text_does() {
        let source = "let a = [\r\n1,\n2]\r\n\r\n\r\n# end";
        assert_eq!(anew(source), "let a = [\r\n  1,\r\n  2]\r\n\r\n# end\r\n");
        // The line ends inside a text are of the text.
        let source = "let a = \"x\r\ny\"\r\nlet   b = 1\r\n";
        assert_eq!(anew(source), "let a = \"x\r\ny\"\r\nlet b = 1\r\n");
        let source = "\u{feff}let   a = 1\n";
        assert_eq!(anew(source), "\u{feff}let a = 1\n");
        // The first line is the first that ends outside a text in quotes: an empty line
        // that goes, and a line of another text, say nothing of the others.
        assert_eq!(anew("\nlet a = \"x\r\ny\"\n"), "let a = \"x\r\ny\"\n");
        assert_eq!(anew("let a = \"x\r\ny\""), "let a = \"x\r\ny\"\n");
        let source = "let a = 'x\ny'\r\nlet   b = 1\n";
        assert_eq!(anew(source), "let a = 'x\ny'\r\nlet b = 1\r\n");
        // The lines after the first end as it does, however they ended.
        assert_eq!(anew("let a = 1\nlet b = 2\r\n"), "let a = 1\nlet b = 2\n");
    }

    #[test]
    fn a_text_that_the_grammar_refuses_is_not_laid_out() {
        let refused = |source: &str| match laid_out(source) {
            Err(LayoutError::Refused(found)) => found,
            other => panic!("{source}: {other:?}"),
        };
        let found = refused("let a = \n");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].code, crate::Code::Syntax);
        // An error with a fix is an error: the fix is put in first.
        let found = refused("let a = true && false\n");
        assert_eq!(found[0].fix.as_deref(), Some("and"));
        // A warning is none.
        assert_eq!(anew("let a   = '\\n'\n"), "let a = '\\n'\n");
        // A text over the limit of a file is not read.
        let long = format!("let a = \"{}\"\n", "x".repeat(FILE_LIMIT));
        assert_eq!(refused(&long).len(), 1);
        // A name that nothing gives is no matter of the layout.
        assert_eq!(
            anew("let a   = nowhere.at_all(1)\n"),
            "let a = nowhere.at_all(1)\n"
        );
    }

    /// The marks that are written in two ways, each in both of its ways.
    #[test]
    fn a_mark_is_written_by_what_it_is() {
        for (source, wanted) in [
            // A block and a record.
            ("fn f(a) {return {a:a}}", "fn f(a) { return {a: a} }\n"),
            ("action a() {out.print {}}", "action a() { out.print {} }\n"),
            (
                "action a() {if true {} else {}}",
                "action a() { if true {} else {} }\n",
            ),
            // A sign and a difference.
            ("let a = b-1", "let a = b - 1\n"),
            ("let a = b - - 1", "let a = b - -1\n"),
            ("let a = [- 1,-b,2-3]", "let a = [-1, -b, 2 - 3]\n"),
            ("let a = f(- 1)-(- 2)", "let a = f(-1) - (-2)\n"),
            (
                "let a = -9223372036854775808",
                "let a = -9223372036854775808\n",
            ),
            (
                "action a() {\nb -1\nb c -1\nb c=-1\n}",
                "action a() {\n  b -1\n  b c - 1\n  b c=-1\n}\n",
            ),
            // The brackets of a call and of a value.
            ("let a = f (1)*(2+3)", "let a = f(1) * (2 + 3)\n"),
            ("let a = not(b) and(c)", "let a = not (b) and (c)\n"),
            (
                "let a = if(b)then(c)else(d)",
                "let a = if (b) then (c) else (d)\n",
            ),
            (
                "action a() {\nb(1)\nb (1) c=(2)\n}",
                "action a() {\n  b (1)\n  b (1) c=(2)\n}\n",
            ),
            // The brackets of a place and of a list.
            ("let a = b [0] [1]+[2] [0]", "let a = b[0][1] + [2][0]\n"),
            (
                "let a = f(1) [0]+\"ab\" [0]+{k:1} [\"k\"]",
                "let a = f(1)[0] + \"ab\"[0] + {k: 1}[\"k\"]\n",
            ),
            (
                "action a() {\nb[1]\nb c[1]\nset c [0] . d=[1]\n}",
                "action a() {\n  b [1]\n  b c[1]\n  set c[0].d = [1]\n}\n",
            ),
            (
                "let a = x in[1]and[2]==[ ]",
                "let a = x in [1] and [2] == []\n",
            ),
            // The `=` of a name and of an argument.
            (
                "action a(b=1) {\nc d = 1 e= 2\nlet f=g(h = 1,i=j=>k)\n}",
                "action a(b = 1) {\n  c d=1 e=2\n  let f = g(h=1, i=j => k)\n}\n",
            ),
            ("keep a=1", "keep a = 1\n"),
        ] {
            assert_eq!(anew(source), wanted, "{source}");
        }
    }

    #[test]
    fn what_is_laid_out_holds_every_token_and_comment_of_the_text() {
        let source = "let a = [1, 2] # two\n";
        assert!(reads_alike(source, "let a=[1,2]# two\n"));
        // A token more or less, another one, another line, another comment.
        for other in [
            "let a = [1, 2, 3] # two\n",
            "let a = [1, 3] # two\n",
            "let a = [1,\n2] # two\n",
            "let a = [1, 2] # three\n",
            "let a = [1, 2]\n# two\n",
            "let a = [1, 2]\n",
        ] {
            assert!(!reads_alike(source, other), "{other}");
        }
        // Read as characters alone: a line that goes on is not joined to the one above,
        // though its first token is the first of no line for the reader; and what the
        // reader left out of its tokens is still held.
        let source = "let a = b\n  ?? c\n";
        assert!(reads_alike(source, "let a = b\n?? c\n"));
        assert!(!reads_alike(source, "let a = b ?? c\n"));
        assert!(!reads_alike("let a = b ?? c\n", source));
        let characters = |text: &str| dense(text).collect::<Vec<_>>();
        assert_eq!(
            characters(" a\t b\r\n\n \nc"),
            [(b'a', true), (b'b', false), (b'c', true)]
        );
        assert_ne!(characters("wait 10min\n"), characters("wait 10\n"));
        // A first line that the system reads stays at the head of the text.
        assert!(reads_alike("#!x\nlet a = 1\n", "#!x\nlet a=1\n"));
        assert!(!reads_alike("#!x\nlet a = 1\n", "  #!x\nlet a = 1\n"));
    }

    /// The margin of a text block and its empty lines may be another. What stands behind the
    /// margin may not, nor may the way in which it is written.
    #[test]
    fn a_text_block_is_held_by_its_value_and_by_how_it_is_written() {
        let source = "let a = f\"\"\"\n    b\\t \n      {c}\n\n    \"\"\"\n";
        for other in [
            "let a = f\"\"\"\n  b\\t \n    {c}\n\n  \"\"\"\n",
            "let a = f\"\"\"\nb\\t \n  {c}\n\t\n\"\"\"\n",
            "let a = f\"\"\"\r\n  b\\t \r\n    {c}\r\n\r\n  \"\"\"\n",
        ] {
            assert!(reads_alike(source, other), "{other}");
        }
        for other in [
            // White space at the end of a line, and a line that stands further in.
            "let a = f\"\"\"\n    b\\t\n      {c}\n\n    \"\"\"\n",
            "let a = f\"\"\"\n    b\\t \n     {c}\n\n    \"\"\"\n",
            // An empty line less.
            "let a = f\"\"\"\n    b\\t \n      {c}\n    \"\"\"\n",
            // The same value in another way.
            "let a = f\"\"\"\n    b\t \n      {c}\n\n    \"\"\"\n",
            "let a = f\"\"\"\n    b\\t \n      { c }\n\n    \"\"\"\n",
            "let a = f\"b\\t \n  {c}\n\"\n",
        ] {
            assert!(!reads_alike(source, other), "{other}");
        }
        assert!(!reads_alike(
            "let a = \"\"\"\n  b\n  \"\"\"\n",
            "let a = '''\n  b\n  '''\n"
        ));
    }

    #[test]
    fn a_line_that_begins_with_what_needs_a_value_before_it_goes_on() {
        // Each mark and each word at the head of a line that the reader takes for a
        // line that goes on: the line stays a line.
        for leads in [
            "+", "*", "/", "%", "??", "==", "!=", "<", "<=", ">", ">=", "and", "or", "in",
            "starts", "ends", "matches",
        ] {
            let source = format!("let a = b\n{leads}   c\n");
            assert_eq!(
                anew(&source),
                format!("let a = b\n  {leads} c\n"),
                "{leads}"
            );
        }
    }

    #[test]
    fn a_line_that_goes_on_with_a_part_of_a_bracket_stands_in_from_that_part() {
        for (source, wanted) in [
            // An element, and a bracket that is opened on the line that goes on.
            (
                "let a = [\nf(a)\n+ g(\nb,\nc\n),\nd\n]\n",
                "let a = [\n  f(a)\n    + g(\n      b,\n      c\n    ),\n  d\n]\n",
            ),
            // One that begins on the line of the bracket goes on from that line.
            (
                "let a = [b\n+ c,\nd\n+ e]\n",
                "let a = [b\n  + c,\n  d\n    + e]\n",
            ),
            // A field, whose value may begin on a line of its own; an argument, and one
            // with its name; a parameter.
            (
                "let a = {\nb: c\nor d,\ne:\nf\n}\n",
                "let a = {\n  b: c\n    or d,\n  e:\n    f\n}\n",
            ),
            (
                "let a = f(\nb\n+ c,\nby=d =>\nd\n+ 1\n)\n",
                "let a = f(\n  b\n    + c,\n  by=d =>\n    d\n    + 1\n)\n",
            ),
            (
                "fn f(\na: \"b\"\n| \"c\",\nd\n) = a\n",
                "fn f(\n  a: \"b\"\n    | \"c\",\n  d\n) = a\n",
            ),
            // The parts of a list and of a record that are made.
            (
                "let a = [\nb\n+ c\nfor b in d\nor e\nwhere b\n!= 1\ntake 2\n]\n",
                "let a = [\n  b\n    + c\n  for b in d\n    or e\n  where b\n    != 1\n  take 2\n]\n",
            ),
            (
                "let a = {\n(b):\nc\nfor b in d\n}\n",
                "let a = {\n  (b):\n    c\n  for b in d\n}\n",
            ),
            // The `where` of a value that looks for an element belongs to that value.
            (
                "let a = [\nfirst b in c\nwhere b\n]\n",
                "let a = [\n  first b in c\n    where b\n]\n",
            ),
            // A `let` at the head of a value, and the value.
            (
                "let a = (\nlet b = c\n+ d\nlet e = b; e\nor b\n)\n",
                "let a = (\n  let b = c\n    + d\n  let e = b; e\n    or b\n)\n",
            ),
            // A comma after the last one stays, and stands for no other.
            (
                "let a = [\nf(\nb,\n),\n]\n",
                "let a = [\n  f(\n    b,\n  ),\n]\n",
            ),
            // A mark that parts two of them goes on with none.
            (
                "let a = [\nb\n+ c\n, d\n]\n",
                "let a = [\n  b\n    + c\n  , d\n]\n",
            ),
            // A comment stands as the line after it.
            (
                "let a = [\nb\n# c\n+ d,\n# e\nf\n]\n",
                "let a = [\n  b\n    # c\n    + d,\n  # e\n  f\n]\n",
            ),
        ] {
            assert_eq!(anew(source), wanted, "{source}");
        }
    }

    #[test]
    fn a_line_that_begins_with_a_semicolon_stands_as_a_step() {
        let source = "action a() {\nb\n; c\n    ;d\n}\n";
        assert_eq!(anew(source), "action a() {\n  b\n  ; c\n  ; d\n}\n");
        assert_eq!(
            anew("let a = 1\n  ;\n  ;let b = 2\n"),
            "let a = 1\n;\n; let b = 2\n"
        );
        // A first line that says what runs the file stands as the line after it, and
        // that line stands at no level: the system finds `#!` where it looks for it.
        let script = "#!/usr/bin/env -S cotl run\n;\naction main() {\n  out.print 1\n}\n";
        assert_eq!(anew(script), script);
    }

    #[test]
    fn an_else_stands_as_the_line_on_which_its_block_was_opened() {
        // The block before it was opened on a line that goes on: the `else` stands as
        // that line, and not as the step.
        let source = "action a() {\nif b\nand c {\nd\n}\nelse {\ne\n}\n}\n";
        let wanted = concat!(
            "action a() {\n",
            "  if b\n",
            "    and c {\n",
            "      d\n",
            "    }\n",
            "    else {\n",
            "      e\n",
            "    }\n",
            "}\n",
        );
        assert_eq!(anew(source), wanted);
        // The `}` before it closes a line of the block: the `else` stands as the line
        // of the `{`.
        let source = "action a() {\nif b {\nstop }\nelse { c }\n}\n";
        assert_eq!(
            anew(source),
            "action a() {\n  if b {\n    stop }\n  else { c }\n}\n"
        );
    }

    #[test]
    fn the_spaces_at_the_end_of_a_comment_go_and_its_empty_line_stays() {
        assert_eq!(
            anew("let a = 1 # x\t \t\n# y\t\r\n"),
            "let a = 1 # x\n# y\n"
        );
        // A comment that stands apart from the item under it describes nothing, and
        // stays apart.
        assert_eq!(anew("# about\n\n\nlet a = 1\n"), "# about\n\nlet a = 1\n");
        assert_eq!(anew("# about\nlet a = 1\n"), "# about\nlet a = 1\n");
    }

    #[test]
    fn a_bracket_is_written_by_what_it_is_wherever_a_value_stands() {
        // A list after `+` begins a value, and a space stands before it. The tree says
        // so, at every place of the grammar that holds a value: each text has such a
        // list at one of them or at several.
        for written in [
            "fn f(a = n + [1][0]) = a\n",
            "action a(b = n + [1][0]) { stop }\n",
            "example f(1) given {a: n + [1][0]} gives 2\n",
            "action a() { set xs[n + [1][0]] = 0 }\n",
            "action a() { for x in xs where n + [1][0] take n + [2][0] { stop } }\n",
            "action a() { wait until n + [1][0] up to n + [5s][0] }\n",
            "action a() { notify text=n + [1][0] }\n",
            "action a() { notify \"x\" retry n + [3][0] wait n + [1s][0] }\n",
            "action a() { notify x each x in xs where n + [1][0] take n + [2][0] parallel n + [3][0] }\n",
            "let a = xs[n + [1][0]]\n",
            "let a = [n + [x][0] for x in xs where n + [1][0] take n + [2][0]]\n",
            "let a = {(n + [1][0]): 1, b: n + [1][0]}\n",
            "let a = {(n + [x][0]): n + [x][0] for x in xs where n + [1][0] take n + [2][0]}\n",
            "let a = (n + [1][0]).b\n",
            "let a = (n + [1][0])[n + [1][0]]\n",
            "fn f(a) = (let b = n + [1][0]; b)\n",
        ] {
            assert_eq!(anew(&written.replace("+ [", "+[")), written);
            assert_eq!(anew(&written.replace("+ [", "+  [")), written);
        }
    }

    #[test]
    fn a_layout_over_the_limit_of_a_file_is_not_written() {
        // Lines that stand sixty levels in: each is some hundred and twenty characters
        // longer in the layout than in the text.
        let deep = |lines: usize| {
            let mut text = String::from("let a = ");
            text.push_str(&"[\n".repeat(60));
            text.push_str(&"1,\n".repeat(lines));
            text.push_str("1\n");
            text.push_str(&"]\n".repeat(60));
            text
        };
        let fits = deep(8_000);
        let laid = anew(&fits);
        assert!(fits.len() < 30_000 && laid.len() > 900_000 && laid.len() <= FILE_LIMIT);
        assert_eq!(laid_out(&deep(9_000)), Err(LayoutError::TooLong));
        // The largest text that is read, as deep: it is not written out to be measured.
        let long = deep(349_000);
        assert!(long.len() <= FILE_LIMIT);
        assert_eq!(laid_out(&long), Err(LayoutError::TooLong));
    }

    #[test]
    fn the_end_of_the_last_line_counts_to_the_limit_of_a_file() {
        // A text that is laid out already but for the end of its last line, which the
        // layout writes: `bytes` long without it.
        let at = |bytes: usize| {
            let (first, last) = ("let a = 1\n", "let b = 2");
            let filled = bytes - first.len() - last.len();
            let mut text = String::from(first);
            // Lines of a hundred bytes, and one that is as long as what is left.
            for _ in 0..filled / 100 - 1 {
                text.push_str(&format!("# {}\n", "x".repeat(97)));
            }
            let left = bytes - text.len() - last.len();
            text.push_str(&format!("# {}\n", "x".repeat(left - 3)));
            text.push_str(last);
            assert_eq!(text.len(), bytes);
            text
        };
        // One byte under the limit, the layout is a file of just the limit.
        let under = at(FILE_LIMIT - 1);
        assert_eq!(anew(&under), format!("{under}\n"));
        // At the limit it would be a file that no reader takes, and is not written.
        assert_eq!(laid_out(&at(FILE_LIMIT)), Err(LayoutError::TooLong));
        // So with a comment behind the last token, which is written with that end.
        let commented = format!("{} # said", at(FILE_LIMIT - 7));
        assert_eq!(commented.len(), FILE_LIMIT);
        assert_eq!(laid_out(&commented), Err(LayoutError::TooLong));
    }

    #[test]
    fn the_mark_at_the_head_of_a_file_is_no_part_of_its_first_line() {
        // The layout of a text behind the mark is the mark and the layout of the text:
        // the empty lines at its head go, as at the head of any text.
        for text in [
            "\nlet   a = 1\n",
            "\n\n# said\nlet a = 1\n",
            "\r\n\r\nlet a = [\r\n1]\r\n",
            "\n#!/usr/bin/env cotl\nlet a = 1\n",
            "#!/usr/bin/env cotl\n\nlet a = 1\n",
            "\n",
            "",
            "   \n\t\n# said",
        ] {
            let marked = format!("\u{feff}{text}");
            assert_eq!(anew(&marked), format!("\u{feff}{}", anew(text)), "{text:?}");
        }
        assert_eq!(anew("\u{feff}\nlet   a = 1\n"), "\u{feff}let a = 1\n");
        // A mark is neither gained nor lost.
        assert!(!reads_alike("\u{feff}let a = 1\n", "let a = 1\n"));
        assert!(!reads_alike("let a = 1\n", "\u{feff}let a = 1\n"));
        assert!(reads_alike("\u{feff}\nlet a = 1\n", "\u{feff}let a = 1\n"));
        // The line that says what runs the file stays the first behind the mark.
        assert!(!reads_alike(
            "\u{feff}#!/bin/cotl\nlet a = 1\n",
            "\u{feff}\n#!/bin/cotl\nlet a = 1\n"
        ));
    }
}

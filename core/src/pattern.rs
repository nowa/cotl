//! Patterns (RFC 0017, "The language: values"): the syntax of RE2 without `\C`, with
//! `\pL`, `\pN` and `\pZ` as the only named classes of Unicode, and with the flags `i`, `m`
//! and `s`.
//!
//! A pattern is read into a tree, the tree is written out as instructions, and a text
//! is matched by going through it once with every place of the instructions that it
//! may have reached, the one that the pattern prefers first. Nothing is tried again, so
//! the time is at most in proportion to the length of the text times the size of the
//! pattern, whatever the two are.
//!
//! Three things are narrower than in RE2, and each is told when the pattern is read.
//! Brackets stand 64 deep at most, as in the language itself. `\pL` is what the
//! standard library calls alphabetic and no number, which also takes the marks that
//! belong to letters. And where case does not count, two characters are the same
//! where they become the same one character in upper case and then in lower case,
//! as the standard library has the two: a character that is written, and a class that
//! holds it, take the same characters of a text.

mod automaton;
mod held;

use std::fmt;
use std::rc::Rc;

use automaton::Automaton;
use held::Held;
pub(crate) use held::Together;

use crate::CHECKS;
use crate::failure::{Fallible, Work};
use crate::pack::Limits;

/// The largest size of a pattern.
pub(crate) const MOST_SIZE: u64 = 10_000;

/// How many bytes of the text of a pattern have a size of one at least.
const BYTES_OF_ONE: usize = 16;

/// The largest count of a repetition.
const MOST_COUNT: u32 = 1_000;

/// How deep the brackets of a pattern stand inside one another.
const DEEPEST: u32 = 64;

/// Why a text is no pattern, and where in it, in bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatternError {
    /// The offset in the text of the pattern, in bytes.
    pub at: usize,
    /// What is wrong.
    pub message: String,
    /// How what was meant is written, where the reader knows what was meant.
    pub hint: Option<&'static str>,
}

/// What is wrong and the byte at which it is, as `this `)` closes no `(` (at byte
/// 4)`. The hint is not written.
impl fmt::Display for PatternError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (at byte {})", self.message, self.at)
    }
}

impl std::error::Error for PatternError {}

/// What other syntaxes of patterns have and this one has not, because a pattern is
/// matched in one pass over the text: each is told with the way to write it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outside {
    /// `(?=…)`.
    Ahead,
    /// `(?!…)`.
    NotAhead,
    /// `(?<=…)`.
    Behind,
    /// `(?<!…)`.
    NotBehind,
    /// `\1`, `(?P=name)`, `\k<name>` and `\g{1}`.
    Back,
}

impl Outside {
    fn message(self) -> &'static str {
        match self {
            Self::Ahead | Self::NotAhead => "a group that looks ahead is not of this syntax",
            Self::Behind | Self::NotBehind => "a group that looks behind is not of this syntax",
            Self::Back => "a pattern cannot ask for what a group took before",
        }
    }

    /// Each names what the language has for it and, after `: `, shows it in cotl.
    /// What is shown is another search than the group's: a match takes more of the
    /// text, and groups are compared as the search divided the text among them.
    fn hint(self) -> &'static str {
        match self {
            Self::Ahead => {
                "match what it looks at as well and take the wanted part as a group, or make it a test of its own with `and` or `where`: re.find(t, re\"(\\w+)=\").groups[0]"
            }
            Self::NotAhead => {
                "match without it and leave matches out with `where`, or match what it looks at as a group that may be missing and keep where it is `none`: [m.text for m in re.all(t, re\"\\w+\") where not (m.text matches re\"^tmp\")]"
            }
            Self::Behind => {
                "match what it looks at as well and take the wanted part as a group: re.find(t, re\"=(\\w+)\").groups[0]"
            }
            Self::NotBehind => {
                "match what stands before as well and take the wanted part as a group: re.find(t, re\"(?:^|[^=])(\\w+)\").groups[0]"
            }
            Self::Back => {
                "take the parts as groups and compare them, where the pattern divides a text in one way only: any m in re.all(t, re\"^(\\w+)=(\\w+)$\") where m.groups[0] == m.groups[1]"
            }
        }
    }
}

/// A pattern that was read. What it is matched with is made at its first use.
#[derive(Debug)]
pub struct Pattern {
    text: Rc<str>,
    /// How many of its groups capture.
    groups: usize,
    size: u64,
    held: Rc<Held>,
}

impl Clone for Pattern {
    fn clone(&self) -> Self {
        Self {
            text: self.text.clone(),
            groups: self.groups,
            size: self.size,
            held: self.held.beside(),
        }
    }
}

/// What the matcher goes by, made of the text of a pattern.
#[derive(Debug)]
struct Code {
    insts: Vec<Inst>,
    classes: Vec<Class>,
    /// The character that every match begins with, where there is one.
    first: Option<char>,
    /// Whether a match can only begin where the text does.
    at_start: bool,
}

impl Code {
    /// How many bytes it holds.
    fn bytes(&self) -> usize {
        size_of::<Self>()
            + self.insts.capacity() * size_of::<Inst>()
            + self.classes.capacity() * size_of::<Class>()
            + self.classes.iter().map(Class::bytes).sum::<usize>()
    }

    /// Whether an instruction that takes a character takes this one.
    #[inline(always)]
    fn takes(&self, inst: Inst, character: char) -> bool {
        match inst {
            Inst::Char(wanted) => wanted == character,
            Inst::Fold(wanted) => wanted == folded(character),
            Inst::Any => true,
            Inst::AnyButLine => character != '\n',
            Inst::Class(class) => self.classes[class as usize].takes(character),
            _ => false,
        }
    }
}

/// A place between two characters that a pattern asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Look {
    /// The start of the text.
    Start,
    /// The end of the text.
    End,
    /// The start of a line.
    LineStart,
    /// The end of a line.
    LineEnd,
    /// Between a character of a word and one that is none.
    WordEdge,
    /// Anywhere else.
    NotWordEdge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Inst {
    /// This character.
    Char(char),
    /// This character in either case: it is kept as `folded` gives it.
    Fold(char),
    /// Any character.
    Any,
    /// Any character other than the end of a line.
    AnyButLine,
    /// A character of a class.
    Class(u32),
    /// Goes on at the first place, and at the second where that way does not match.
    Split(u32, u32),
    Jump(u32),
    /// Notes where the text is, as the start or the end of a group.
    Save(u32),
    Look(Look),
    Match,
}

/// The one character that a character becomes in upper case, or itself.
fn upper(character: char) -> char {
    let mut upper = character.to_uppercase();
    match (upper.next(), upper.next()) {
        (Some(one), None) => one,
        _ => character,
    }
}

/// The one character that a character becomes in lower case, or itself.
fn lower(character: char) -> char {
    let mut lower = character.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(one), None) => one,
        _ => character,
    }
}

/// A character as it is compared where case does not count.
fn folded(character: char) -> char {
    if character.is_ascii() {
        character.to_ascii_lowercase()
    } else {
        lower(upper(character))
    }
}

fn is_word(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_'
}

/// `\pL`: a letter.
fn is_letter(character: char) -> bool {
    character.is_alphabetic() && !character.is_numeric()
}

/// `\pZ`: a space or another separator, which are the categories Zs, Zl and Zp of Unicode.
const SEPARATORS: [(char, char); 8] = [
    ('\u{20}', '\u{20}'),
    ('\u{a0}', '\u{a0}'),
    ('\u{1680}', '\u{1680}'),
    ('\u{2000}', '\u{200a}'),
    ('\u{2028}', '\u{2029}'),
    ('\u{202f}', '\u{202f}'),
    ('\u{205f}', '\u{205f}'),
    ('\u{3000}', '\u{3000}'),
];

/// The characters that another character of their own fold does not become: not as
/// it is, nor in lower case, in upper case or folded. `K` is one, since the sign of
/// the kelvin folds to `k` and becomes no `K`. Where case does not count, a class that
/// holds one of them holds its fold as well, and a character of a text is then found
/// by those four forms of it. They are in order, and a test computes them anew from the
/// standard library, whose tables they follow.
const ODD: [char; 63] = [
    '\u{4b}', '\u{b5}', '\u{c5}', '\u{131}', '\u{17f}', '\u{1c5}', '\u{1c8}', '\u{1cb}', '\u{1f2}',
    '\u{345}', '\u{398}', '\u{3a9}', '\u{3c2}', '\u{3d0}', '\u{3d1}', '\u{3d5}', '\u{3d6}',
    '\u{3f0}', '\u{3f1}', '\u{3f4}', '\u{3f5}', '\u{1c80}', '\u{1c81}', '\u{1c82}', '\u{1c83}',
    '\u{1c84}', '\u{1c85}', '\u{1c86}', '\u{1c87}', '\u{1c88}', '\u{1e9b}', '\u{1e9e}', '\u{1f88}',
    '\u{1f89}', '\u{1f8a}', '\u{1f8b}', '\u{1f8c}', '\u{1f8d}', '\u{1f8e}', '\u{1f8f}', '\u{1f98}',
    '\u{1f99}', '\u{1f9a}', '\u{1f9b}', '\u{1f9c}', '\u{1f9d}', '\u{1f9e}', '\u{1f9f}', '\u{1fa8}',
    '\u{1fa9}', '\u{1faa}', '\u{1fab}', '\u{1fac}', '\u{1fad}', '\u{1fae}', '\u{1faf}', '\u{1fbc}',
    '\u{1fbe}', '\u{1fcc}', '\u{1ffc}', '\u{2126}', '\u{212a}', '\u{212b}',
];

/// Ranges of code points, both ends inside.
type Ranges = Vec<(u32, u32)>;

/// Puts ranges in order and joins those that meet.
fn joined(ranges: &mut Ranges) {
    ranges.sort();
    let mut joined: Ranges = Vec::with_capacity(ranges.len());
    for (low, high) in ranges.drain(..) {
        match joined.last_mut() {
            Some(last) if low <= last.1.saturating_add(1) => last.1 = last.1.max(high),
            _ => joined.push((low, high)),
        }
    }
    *ranges = joined;
}

/// What two lists of ranges both hold. Each is in order, and its ranges are apart.
fn both(a: &[(u32, u32)], b: &[(u32, u32)]) -> Ranges {
    let mut both = Vec::new();
    let (mut at_a, mut at_b) = (0, 0);
    while let (Some(in_a), Some(in_b)) = (a.get(at_a), b.get(at_b)) {
        let (low, high) = (in_a.0.max(in_b.0), in_a.1.min(in_b.1));
        if low <= high {
            both.push((low, high));
        }
        // The one that ends first has nothing more in the other.
        if in_a.1 < in_b.1 {
            at_a += 1;
        } else {
            at_b += 1;
        }
    }
    both
}

/// Adds to ranges the fold of each odd character that they hold.
fn with_folds(ranges: &mut Ranges) {
    let mut folds = Vec::new();
    for (low, high) in ranges.iter() {
        let from = ODD.partition_point(|odd| (*odd as u32) < *low);
        let odd = ODD[from..].iter().take_while(|odd| **odd as u32 <= *high);
        folds.extend(odd.map(|odd| (folded(*odd) as u32, folded(*odd) as u32)));
    }
    ranges.extend(folds);
}

/// Whether ranges that are in order and apart hold one of some characters.
fn holds(ranges: &[(u32, u32)], forms: &[char]) -> bool {
    forms.iter().any(|form| {
        let code = *form as u32;
        let at = ranges.partition_point(|(_, high)| *high < code);
        ranges.get(at).is_some_and(|(low, _)| *low <= code)
    })
}

/// A set of characters: ranges of them, and the named classes.
#[derive(Clone, Debug, Default)]
struct Set {
    /// The characters that it holds. In order and apart once the set is closed.
    ranges: Ranges,
    /// Where there are any, it also holds every character that these do not: `\D`,
    /// `\S`, `\W` and `[:^name:]` are written so. Two of them hold every character
    /// that is not in both, so what is kept is what both hold.
    outside: Option<Ranges>,
    /// Whether it holds every letter, and whether every character that is none.
    letters: [bool; 2],
    /// The same for numbers.
    numbers: [bool; 2],
}

impl Set {
    /// These characters, or every character but them.
    fn of(ranges: &[(char, char)], turned: bool) -> Self {
        let mut ranges: Ranges = ranges
            .iter()
            .map(|(low, high)| (*low as u32, *high as u32))
            .collect();
        if turned {
            joined(&mut ranges);
            Self {
                outside: Some(ranges),
                ..Self::default()
            }
        } else {
            Self {
                ranges,
                ..Self::default()
            }
        }
    }

    fn add(&mut self, other: &Self) {
        self.ranges.extend(&other.ranges);
        self.outside = match (self.outside.take(), &other.outside) {
            (Some(mine), Some(theirs)) => Some(both(&mine, theirs)),
            (mine, theirs) => mine.or_else(|| theirs.clone()),
        };
        for at in 0..2 {
            self.letters[at] |= other.letters[at];
            self.numbers[at] |= other.numbers[at];
        }
    }

    /// Makes the set ready to be asked: its ranges in order and apart, and, where case
    /// does not count, with the folds that `has` cannot find by itself.
    fn close(&mut self, fold: bool) {
        for ranges in std::iter::once(&mut self.ranges).chain(&mut self.outside) {
            if fold {
                with_folds(ranges);
            }
            joined(ranges);
        }
    }

    /// Gives back the room that its ranges had before they were joined.
    fn shrink(&mut self) {
        self.ranges.shrink_to_fit();
        if let Some(outside) = &mut self.outside {
            outside.shrink_to_fit();
        }
    }

    /// Whether it holds a character, which is given in each form that counts as it: the
    /// character itself, and where case does not count the others that it becomes.
    fn has(&self, forms: &[char]) -> bool {
        let character = forms[0];
        holds(&self.ranges, forms)
            || (self.outside.as_ref()).is_some_and(|outside| !holds(outside, forms))
            || (self.letters[0] && is_letter(character))
            || (self.letters[1] && !is_letter(character))
            || (self.numbers[0] && character.is_numeric())
            || (self.numbers[1] && !character.is_numeric())
    }
}

/// A class in square brackets, or one that an escape names.
#[derive(Clone, Debug)]
struct Class {
    set: Set,
    /// Whether it is every character that the set does not hold.
    turned: bool,
    /// Whether case does not count.
    fold: bool,
}

impl Class {
    /// How many bytes lie behind it.
    fn bytes(&self) -> usize {
        let outside = self.set.outside.as_ref().map_or(0, Vec::capacity);
        (self.set.ranges.capacity() + outside) * size_of::<(u32, u32)>()
    }

    fn takes(&self, character: char) -> bool {
        let found = if self.fold {
            self.set.has(&[
                character,
                lower(character),
                upper(character),
                folded(character),
            ])
        } else {
            self.set.has(&[character])
        };
        found != self.turned
    }
}

/// The classes that have a name between `[:` and `:]`.
fn named_class(name: &str, turned: bool) -> Option<Set> {
    let ranges: &[(char, char)] = match name {
        "alnum" => &[('0', '9'), ('A', 'Z'), ('a', 'z')],
        "alpha" => &[('A', 'Z'), ('a', 'z')],
        "ascii" => &[('\0', '\x7f')],
        "blank" => &[('\t', '\t'), (' ', ' ')],
        "cntrl" => &[('\0', '\x1f'), ('\x7f', '\x7f')],
        "digit" => &[('0', '9')],
        "graph" => &[('!', '~')],
        "lower" => &[('a', 'z')],
        "print" => &[(' ', '~')],
        "punct" => &[('!', '/'), (':', '@'), ('[', '`'), ('{', '~')],
        "space" => &[('\t', '\r'), (' ', ' ')],
        "upper" => &[('A', 'Z')],
        "word" => &[('0', '9'), ('A', 'Z'), ('a', 'z'), ('_', '_')],
        "xdigit" => &[('0', '9'), ('A', 'F'), ('a', 'f')],
        _ => return None,
    };
    Some(Set::of(ranges, turned))
}

/// A pattern as a tree.
#[derive(Debug)]
enum Node {
    Empty,
    /// A character, and whether its case does not count.
    Char(char, bool),
    /// Any character, and whether the end of a line is one.
    Any(bool),
    Class(u32),
    Look(Look),
    /// A group, with its number where it captures.
    Group(Box<Node>, Option<u32>),
    Concat(Vec<Node>),
    Alternate(Vec<Node>),
    Repeat {
        node: Box<Node>,
        least: u32,
        most: Option<u32>,
        greedy: bool,
    },
}

#[derive(Clone, Copy, Default)]
struct Flags {
    /// `i`: case does not count.
    fold: bool,
    /// `m`: `^` and `$` are of each line.
    lines: bool,
    /// `s`: `.` takes the end of a line.
    dot_all: bool,
}

/// What an escape is.
enum Escaped {
    Char(char),
    Set(Set),
    Look(Look),
    /// `\Q`: the characters up to `\E` stand for themselves.
    Quote,
}

struct Parser<'a> {
    text: &'a str,
    at: usize,
    groups: u32,
    depth: u32,
    classes: Vec<Class>,
}

type Parsed<T> = Result<T, PatternError>;

impl Parser<'_> {
    fn fail<T>(&self, at: usize, message: impl Into<String>) -> Parsed<T> {
        Err(PatternError {
            at,
            message: message.into(),
            hint: None,
        })
    }

    fn outside<T>(&self, at: usize, what: Outside) -> Parsed<T> {
        Err(PatternError {
            at,
            message: what.message().to_owned(),
            hint: Some(what.hint()),
        })
    }

    fn peek(&self) -> Option<char> {
        self.text[self.at..].chars().next()
    }

    fn next(&mut self) -> Option<char> {
        let next = self.peek()?;
        self.at += next.len_utf8();
        Some(next)
    }

    fn eat(&mut self, wanted: char) -> bool {
        let found = self.peek() == Some(wanted);
        if found {
            self.at += wanted.len_utf8();
        }
        found
    }

    fn class(&mut self, set: Set, turned: bool, fold: bool) -> Node {
        let mut set = set;
        set.close(fold);
        self.classes.push(Class { set, turned, fold });
        Node::Class(self.classes.len() as u32 - 1)
    }

    /// Alternatives with `|` between them, up to a `)` or the end. It gives the tree
    /// and its size.
    fn alternatives(&mut self, flags: Flags) -> Parsed<(Node, u64)> {
        // A flag that is set inside holds to the end of the group, past each `|`.
        let mut flags = flags;
        let (mut alternatives, mut size) = (Vec::new(), 0u64);
        loop {
            let mut pieces = Vec::new();
            while !matches!(self.peek(), None | Some('|' | ')')) {
                size = size.saturating_add(self.piece(&mut flags, &mut pieces)?);
            }
            alternatives.push(match pieces.len() {
                0 => Node::Empty,
                1 => pieces.pop().unwrap_or(Node::Empty),
                _ => Node::Concat(pieces),
            });
            if !self.eat('|') {
                break;
            }
            size += 1;
        }
        let node = if alternatives.len() == 1 {
            alternatives.pop().unwrap_or(Node::Empty)
        } else {
            Node::Alternate(alternatives)
        };
        Ok((node, size))
    }

    /// One thing of a pattern with what repeats it, put at the end of `pieces`. It
    /// gives its size.
    fn piece(&mut self, flags: &mut Flags, pieces: &mut Vec<Node>) -> Parsed<u64> {
        let start = self.at;
        let before = pieces.len();
        let mut size = self.atom(flags, pieces)?;
        // What a repetition repeats: the last thing that was read.
        let repeat_at = self.at;
        let (least, most) = match self.peek() {
            Some('*') => (0, None),
            Some('+') => (1, None),
            Some('?') => (0, Some(1)),
            Some('{') => match self.count()? {
                Some(count) => count,
                None => return Ok(size),
            },
            _ => return Ok(size),
        };
        let counted = self.text[repeat_at..].starts_with('{');
        if !counted {
            self.at += 1;
        }
        let greedy = !self.eat('?');
        if matches!(self.peek(), Some('*' | '+' | '?'))
            || (self.peek() == Some('{') && self.count_ahead())
        {
            return self.fail(
                self.at,
                "a repetition stands directly after another: put the first in brackets",
            );
        }
        if pieces.len() == before {
            return self.fail(start, "nothing stands here that is repeated");
        }
        let node = pieces.pop().unwrap_or(Node::Empty);
        // The characters before the last one of a `\Q…\E` are not repeated with it.
        let of_last = if pieces.len() > before { 1 } else { size };
        size -= of_last;
        size = size.saturating_add(if counted {
            // Written out as copies: as many as the largest count, or as the least
            // where it has no largest.
            of_last.saturating_mul(u64::from(most.unwrap_or(least)))
        } else {
            of_last + 1
        });
        size += u64::from(!greedy);
        pieces.push(Node::Repeat {
            node: Box::new(node),
            least,
            most,
            greedy,
        });
        Ok(size)
    }

    /// Whether a count in curly brackets stands here, without reading it.
    fn count_ahead(&mut self) -> bool {
        let at = self.at;
        let found = matches!(self.count(), Ok(Some(_)));
        self.at = at;
        found
    }

    /// A count in curly brackets: `{3}`, `{2,}` and `{2,5}`. A `{` that begins none
    /// stands for itself, and nothing is read.
    fn count(&mut self) -> Parsed<Option<(u32, Option<u32>)>> {
        let start = self.at;
        let number = |parser: &mut Self| -> Option<u32> {
            let digits = parser.text[parser.at..]
                .bytes()
                .take_while(u8::is_ascii_digit)
                .count();
            let number = parser.text[parser.at..parser.at + digits]
                .parse::<u32>()
                .ok()
                .filter(|_| digits <= 4);
            parser.at += digits;
            if digits == 0 {
                None
            } else {
                Some(number.unwrap_or(u32::MAX))
            }
        };
        self.at += 1;
        let least = number(self);
        let most = if self.eat(',') {
            if self.peek() == Some('}') {
                None
            } else {
                Some(number(self))
            }
        } else {
            Some(least)
        };
        let (Some(least), true) = (least, self.eat('}')) else {
            self.at = start;
            return Ok(None);
        };
        let most = match most {
            None => None,
            Some(Some(most)) => Some(most),
            Some(None) => {
                self.at = start;
                return Ok(None);
            }
        };
        if least > MOST_COUNT || most.is_some_and(|most| most > MOST_COUNT) {
            return self.fail(
                start,
                format!("a repetition takes a count of {MOST_COUNT} at most"),
            );
        }
        if most.is_some_and(|most| most < least) {
            return self.fail(start, "the second count of a repetition is below its first");
        }
        Ok(Some((least, most)))
    }

    /// One thing that takes a character, or asks for a place, or a group. It gives its
    /// size.
    fn atom(&mut self, flags: &mut Flags, pieces: &mut Vec<Node>) -> Parsed<u64> {
        let start = self.at;
        let Some(character) = self.next() else {
            return Ok(0);
        };
        match character {
            '(' => return self.group(flags, pieces, start),
            '[' => {
                let node = self.brackets(start, flags.fold)?;
                pieces.push(node);
            }
            '.' => pieces.push(Node::Any(flags.dot_all)),
            '^' => pieces.push(Node::Look(if flags.lines {
                Look::LineStart
            } else {
                Look::Start
            })),
            '$' => pieces.push(Node::Look(if flags.lines {
                Look::LineEnd
            } else {
                Look::End
            })),
            '*' | '+' | '?' => {
                return self.fail(
                    start,
                    format!("`{character}` repeats what stands before it, and nothing does"),
                );
            }
            '\\' => match self.escape(start, false)? {
                Escaped::Char(character) => pieces.push(Node::Char(character, flags.fold)),
                Escaped::Set(set) => {
                    let node = self.class(set, false, flags.fold);
                    pieces.push(node);
                }
                Escaped::Look(look) => pieces.push(Node::Look(look)),
                Escaped::Quote => {
                    let mut size = 1;
                    while !self.text[self.at..].starts_with("\\E") {
                        let Some(character) = self.next() else {
                            return Ok(size);
                        };
                        pieces.push(Node::Char(character, flags.fold));
                        size += 1;
                    }
                    self.at += 2;
                    return Ok(size + 1);
                }
            },
            character => pieces.push(Node::Char(character, flags.fold)),
        }
        Ok(1)
    }

    /// A group, after its `(`: one that captures, one that does not, or flags.
    fn group(&mut self, flags: &mut Flags, pieces: &mut Vec<Node>, start: usize) -> Parsed<u64> {
        if self.depth >= DEEPEST {
            return self.fail(
                start,
                format!("the brackets of a pattern stand {DEEPEST} deep at most"),
            );
        }
        let mut inner = *flags;
        let mut captures = true;
        if self.eat('?') {
            captures = false;
            let named = self.eat('P');
            if named || self.peek() == Some('<') {
                // `(?P<name>…)` and `(?<name>…)`: a group with a name captures as one
                // without, and is asked for by its number.
                if !self.eat('<') {
                    // `(?P=name)` asks for what the group of that name took.
                    return match self.peek() {
                        Some('=') => self.outside(start, Outside::Back),
                        _ => self.fail(
                            start,
                            "after `(?P` stands the name of a group: `(?P<name>…)`",
                        ),
                    };
                }
                if !named {
                    match self.peek() {
                        Some('=') => return self.outside(start, Outside::Behind),
                        Some('!') => return self.outside(start, Outside::NotBehind),
                        _ => {}
                    }
                }
                let name = self.at;
                while self.peek().is_some_and(is_word) {
                    self.at += 1;
                }
                if self.at == name || !self.eat('>') {
                    return self.fail(
                        start,
                        "the name of a group is letters, digits and `_` between `<` and `>`",
                    );
                }
                captures = true;
            } else {
                // Flags: `(?i)` for what follows in this group, `(?i:…)` for a group.
                let mut on = true;
                let first = self.at + 1;
                loop {
                    let flag = match self.next() {
                        Some(':') => break,
                        Some(')') => {
                            *flags = inner;
                            return Ok((self.at - start) as u64);
                        }
                        Some('-') if on => {
                            on = false;
                            continue;
                        }
                        Some('i') => &mut inner.fold,
                        Some('m') => &mut inner.lines,
                        Some('s') => &mut inner.dot_all,
                        Some('=') if self.at == first => return self.outside(start, Outside::Ahead),
                        Some('!') if self.at == first => return self.outside(start, Outside::NotAhead),
                        _ => return self.fail(start, "after `(?` stand the flags `i`, `m` and `s`, `-` before those to turn off, and `:` or `)`"),
                    };
                    *flag = on;
                }
            }
        }
        let number = captures.then(|| {
            self.groups += 1;
            self.groups
        });
        // The characters of the head of the group count, as its last bracket does.
        let head = self.text[start..self.at].chars().count() as u64;
        self.depth += 1;
        let (node, size) = self.alternatives(inner)?;
        self.depth -= 1;
        if !self.eat(')') {
            return self.fail(start, "this `(` is not closed");
        }
        pieces.push(Node::Group(Box::new(node), number));
        Ok(head + size + 1)
    }

    /// An escape, after its backslash.
    fn escape(&mut self, start: usize, in_class: bool) -> Parsed<Escaped> {
        let Some(character) = self.next() else {
            return self.fail(start, "a backslash stands at the end of the pattern");
        };
        let digits = |ranges: &[(char, char)], turned: bool| Escaped::Set(Set::of(ranges, turned));
        Ok(match character {
            'a' => Escaped::Char('\x07'),
            'f' => Escaped::Char('\x0c'),
            't' => Escaped::Char('\t'),
            'n' => Escaped::Char('\n'),
            'r' => Escaped::Char('\r'),
            'v' => Escaped::Char('\x0b'),
            'd' | 'D' => digits(&[('0', '9')], character == 'D'),
            'w' | 'W' => digits(
                &[('0', '9'), ('A', 'Z'), ('a', 'z'), ('_', '_')],
                character == 'W',
            ),
            's' | 'S' => digits(
                &[('\t', '\n'), ('\x0c', '\r'), (' ', ' ')],
                character == 'S',
            ),
            'p' | 'P' => {
                let name = if self.eat('{') {
                    let from = self.at;
                    let Some(length) = self.text[from..].find('}') else {
                        return self.fail(start, "this `\\p{` is not closed");
                    };
                    self.at = from + length + 1;
                    &self.text[from..from + length]
                } else {
                    let from = self.at;
                    self.next();
                    &self.text[from..self.at]
                };
                let (name, turn) = match name.strip_prefix('^') {
                    Some(name) => (name, character == 'p'),
                    None => (name, character == 'P'),
                };
                let at = usize::from(turn);
                let mut set = Set::default();
                match name {
                    "L" => set.letters[at] = true,
                    "N" => set.numbers[at] = true,
                    "Z" => set = Set::of(&SEPARATORS, turn),
                    _ => return self.fail(start, "of the named classes of Unicode, a pattern has `\\pL`, a letter, `\\pN`, a number, and `\\pZ`, a space or another separator"),
                }
                Escaped::Set(set)
            }
            'x' => {
                let from = self.at;
                let digits = if self.eat('{') {
                    let Some(length) = self.text[self.at..].find('}') else {
                        return self.fail(start, "this `\\x{` is not closed");
                    };
                    self.at += length + 1;
                    &self.text[from + 1..self.at - 1]
                } else {
                    self.at = (from + 2).min(self.text.len());
                    self.text.get(from..self.at).unwrap_or("")
                };
                let written = digits.bytes().all(|digit| digit.is_ascii_hexdigit())
                    && (digits.len() == 2
                        || (!digits.is_empty() && self.text[from..].starts_with('{')));
                let code = u32::from_str_radix(digits, 16).ok().filter(|_| written);
                match code.and_then(char::from_u32) {
                    Some(character) => Escaped::Char(character),
                    None => return self.fail(start, "after `\\x` stand two digits of base 16, or the number of a character between curly brackets"),
                }
            }
            '0'..='7' => {
                // A digit alone would ask for what a group took before, which a
                // pattern that is matched in one go does not have.
                let more = self.text[self.at..]
                    .bytes()
                    .take(2)
                    .take_while(|byte| (b'0'..=b'7').contains(byte))
                    .count();
                if character != '0' && more == 0 {
                    // In a class no syntax reads it so: there it is a character by
                    // its number, which is written otherwise here.
                    if in_class {
                        return self.fail(
                            start,
                            format!(
                                "`\\{character}` is no escape of this syntax: the character of that number is written `\\x0{character}`"
                            ),
                        );
                    }
                    return self.outside(start, Outside::Back);
                }
                self.at += more;
                let code =
                    u32::from_str_radix(&self.text[self.at - more - 1..self.at], 8).unwrap_or(0);
                Escaped::Char(char::from_u32(code).unwrap_or('\0'))
            }
            'A' if !in_class => Escaped::Look(Look::Start),
            'z' if !in_class => Escaped::Look(Look::End),
            'b' if !in_class => Escaped::Look(Look::WordEdge),
            'B' if !in_class => Escaped::Look(Look::NotWordEdge),
            'Q' if !in_class => Escaped::Quote,
            'C' => {
                return self.fail(
                    start,
                    "`\\C`, one byte, is not of this syntax: a pattern reads characters",
                );
            }
            character if character.is_ascii_punctuation() || character == ' ' => {
                Escaped::Char(character)
            }
            // What other syntaxes write for what a group took before: `\8` and `\9`,
            // `\k<name>`, and `\g` before a number or a curly bracket.
            '8' | '9' | 'k' if !in_class => return self.outside(start, Outside::Back),
            'g' if !in_class
                && self
                    .peek()
                    .is_some_and(|next| next == '{' || next == '-' || next.is_ascii_digit()) =>
            {
                return self.outside(start, Outside::Back);
            }
            character => {
                return self.fail(
                    start,
                    format!("`\\{character}` is no escape of this syntax"),
                );
            }
        })
    }

    /// A class in square brackets, after its `[`.
    fn brackets(&mut self, start: usize, fold: bool) -> Parsed<Node> {
        let turned = self.eat('^');
        let mut set = Set::default();
        let mut first = true;
        loop {
            let at = self.at;
            let Some(character) = self.next() else {
                return self.fail(start, "this `[` is not closed");
            };
            // What stands here: one character, or a set that an escape or a name gives.
            let low = match character {
                ']' if !first => break,
                '[' if self.peek() == Some(':') => {
                    let Some(length) = self.text[self.at..].find(":]") else {
                        return self.fail(at, "this `[:` is not closed with `:]`");
                    };
                    let name = self.text.get(self.at + 1..self.at + length).unwrap_or("");
                    self.at += length + 2;
                    let (name, turn) = name
                        .strip_prefix('^')
                        .map_or((name, false), |name| (name, true));
                    let Some(named) = named_class(name, turn) else {
                        return self.fail(at, format!("`[:{name}:]` is no class of this syntax"));
                    };
                    set.add(&named);
                    None
                }
                '\\' => match self.escape(at, true)? {
                    Escaped::Char(character) => Some(character),
                    Escaped::Set(escaped) => {
                        set.add(&escaped);
                        None
                    }
                    Escaped::Look(_) | Escaped::Quote => None,
                },
                character => Some(character),
            };
            first = false;
            let Some(low) = low else { continue };
            // A range, where a `-` and something other than the last bracket follow.
            let rest = &self.text[self.at..];
            if rest.starts_with('-') && !rest.starts_with("-]") {
                self.at += 1;
                let high_at = self.at;
                let high = match self.next() {
                    Some('\\') => match self.escape(high_at, true)? {
                        Escaped::Char(character) => character,
                        _ => return self.fail(high_at, "a range ends with one character"),
                    },
                    Some(character) => character,
                    None => return self.fail(start, "this `[` is not closed"),
                };
                if high < low {
                    return self.fail(
                        at,
                        format!("the range `{low}-{high}` ends before it begins"),
                    );
                }
                set.ranges.push((low as u32, high as u32));
            } else {
                set.ranges.push((low as u32, low as u32));
            }
        }
        Ok(self.class(set, turned, fold))
    }
}

impl Node {
    /// Whether it may match no character.
    fn may_be_empty(&self) -> bool {
        match self {
            Self::Empty | Self::Look(_) => true,
            Self::Char(..) | Self::Any(_) | Self::Class(_) => false,
            Self::Group(inner, _) => inner.may_be_empty(),
            Self::Concat(nodes) => nodes.iter().all(Self::may_be_empty),
            Self::Alternate(nodes) => nodes.iter().any(Self::may_be_empty),
            Self::Repeat { node, least, .. } => *least == 0 || node.may_be_empty(),
        }
    }
}

/// The place of a choice or of a jump that is filled in later.
const OPEN: u32 = u32::MAX;

/// Writes a tree out as instructions.
struct Writer {
    insts: Vec<Inst>,
}

impl Writer {
    fn here(&self) -> u32 {
        self.insts.len() as u32
    }

    fn put(&mut self, inst: Inst) -> usize {
        self.insts.push(inst);
        self.insts.len() - 1
    }

    /// A choice between a place that is known and one that is filled in later, with
    /// which of the two is preferred.
    fn choice_of(&mut self, known: u32, prefers_known: bool) -> usize {
        self.put(if prefers_known {
            Inst::Split(known, OPEN)
        } else {
            Inst::Split(OPEN, known)
        })
    }

    /// A choice between going on and going past, with whether going on is preferred.
    /// The place past is filled in when it is known.
    fn choice(&mut self, prefers_on: bool) -> usize {
        self.choice_of(self.here() + 1, prefers_on)
    }

    /// Fills the open place of a choice or of a jump with the place that is reached now.
    fn lands(&mut self, at: usize) {
        let here = self.here();
        match &mut self.insts[at] {
            Inst::Split(first, second) => *(if *first == OPEN { first } else { second }) = here,
            Inst::Jump(to) => *to = here,
            _ => {}
        }
    }

    /// Once or more: the thing, and a choice between it again and going on.
    fn once_or_more(&mut self, node: &Node, greedy: bool) {
        let start = self.here();
        self.node(node);
        let again = self.choice_of(start, greedy);
        self.lands(again);
    }

    /// As often as it comes, or never.
    fn any_times(&mut self, node: &Node, greedy: bool) {
        let choice = self.choice(greedy);
        if node.may_be_empty() {
            // A thing that may match nothing is done once or more, or not at all: so
            // the turn that matched nothing ends the repetition, and going on is
            // preferred to what the thing would have matched in its place.
            self.once_or_more(node, greedy);
        } else {
            self.node(node);
            self.put(Inst::Jump(choice as u32));
        }
        self.lands(choice);
    }

    fn node(&mut self, node: &Node) {
        match node {
            Node::Empty => {}
            Node::Char(character, true)
                if folded(*character) != *character || upper(*character) != *character =>
            {
                self.put(Inst::Fold(folded(*character)));
            }
            Node::Char(character, _) => {
                self.put(Inst::Char(*character));
            }
            Node::Any(true) => {
                self.put(Inst::Any);
            }
            Node::Any(false) => {
                self.put(Inst::AnyButLine);
            }
            Node::Class(class) => {
                self.put(Inst::Class(*class));
            }
            Node::Look(look) => {
                self.put(Inst::Look(*look));
            }
            Node::Group(inner, None) => self.node(inner),
            Node::Group(inner, Some(number)) => {
                self.put(Inst::Save(2 * (number - 1)));
                self.node(inner);
                self.put(Inst::Save(2 * (number - 1) + 1));
            }
            Node::Concat(nodes) => {
                for node in nodes {
                    self.node(node);
                }
            }
            Node::Alternate(nodes) => {
                let mut ends = Vec::with_capacity(nodes.len());
                for (at, node) in nodes.iter().enumerate() {
                    if at + 1 < nodes.len() {
                        let choice = self.choice(true);
                        self.node(node);
                        ends.push(self.put(Inst::Jump(OPEN)));
                        self.lands(choice);
                    } else {
                        self.node(node);
                    }
                }
                for end in ends {
                    self.lands(end);
                }
            }
            Node::Repeat {
                node,
                least,
                most,
                greedy,
            } => {
                match most {
                    // Without a largest count: the copies before the last, and the
                    // last once or more.
                    None if *least == 0 => self.any_times(node, *greedy),
                    None => {
                        for _ in 1..*least {
                            self.node(node);
                        }
                        self.once_or_more(node, *greedy);
                    }
                    // Up to so many more: each a choice that leads past all the rest.
                    Some(most) => {
                        for _ in 0..*least {
                            self.node(node);
                        }
                        let choices: Vec<usize> = (*least..*most)
                            .map(|_| {
                                let choice = self.choice(*greedy);
                                self.node(node);
                                choice
                            })
                            .collect();
                        for choice in choices {
                            self.lands(choice);
                        }
                    }
                }
            }
        }
    }
}

impl Pattern {
    /// Reads a pattern.
    pub fn new(text: &str) -> Result<Self, PatternError> {
        let (_, size, groups, _) = Self::read(text)?;
        Ok(Self {
            text: text.into(),
            groups,
            size,
            held: Held::within(Together::default()),
        })
    }

    fn read(text: &str) -> Result<(Node, u64, usize, Vec<Class>), PatternError> {
        let mut parser = Parser {
            text,
            at: 0,
            groups: 0,
            depth: 0,
            classes: Vec::new(),
        };
        // The text is gone through for the instructions, however few it has: a class of
        // many ranges is one. So its length has a size too, which is known before it is
        // read.
        let of_text = (text.len() / BYTES_OF_ONE) as u64;
        if of_text > MOST_SIZE {
            return parser.fail(0, format!("the size of the pattern is {of_text}, and the most is {MOST_SIZE}: each {BYTES_OF_ONE} bytes of its text count as one at least"));
        }
        let (node, size) = parser.alternatives(Flags::default())?;
        if parser.at < text.len() {
            return parser.fail(parser.at, "this `)` closes no `(`");
        }
        if size > MOST_SIZE {
            return parser.fail(0, format!("the size of the pattern is {size}, and the most is {MOST_SIZE}: each repetition with a count is as many copies of what it repeats"));
        }
        let size = size.max(of_text);
        Ok((node, size, parser.groups as usize, parser.classes))
    }

    /// The instructions, which are made at the first use.
    #[inline]
    fn code(&self) -> Rc<Code> {
        self.held.code().unwrap_or_else(|| self.made())
    }

    #[cold]
    #[inline(never)]
    fn made(&self) -> Rc<Code> {
        let (node, _, _, mut classes) = Self::read(&self.text).expect("it was read before");
        let mut writer = Writer { insts: Vec::new() };
        writer.node(&node);
        writer.put(Inst::Match);
        // It is held for long, and counted with the room that it has.
        writer.insts.shrink_to_fit();
        classes.shrink_to_fit();
        classes.iter_mut().for_each(|class| class.set.shrink());
        let first = match writer.insts.first() {
            Some(Inst::Char(character)) => Some(*character),
            _ => None,
        };
        let at_start = matches!(writer.insts.first(), Some(Inst::Look(Look::Start)));
        let code = Rc::new(Code {
            insts: writer.insts,
            classes,
            first,
            at_start,
        });
        self.held.keep_code(&code);
        code
    }

    /// Counts what it holds with what the others of these patterns do.
    pub(crate) fn hold_within(&mut self, together: &Together) {
        self.held = Held::within(together.clone());
    }

    /// Whether what the two hold is counted together.
    #[cfg(test)]
    pub(crate) fn is_held_with(&self, other: &Self) -> bool {
        self.held.together().is(other.held.together())
    }

    /// The size of the pattern: the number of its characters, where an escape and a
    /// class in square brackets count as one, and a repetition with a count as so many
    /// copies of what it repeats. It is one for each 16 bytes of its text at least.
    pub fn size(&self) -> u64 {
        self.size
    }

    /// How many of its groups capture.
    pub fn groups(&self) -> usize {
        self.groups
    }
}

/// One way through the pattern that is still open.
#[derive(Clone)]
struct Thread {
    pc: u32,
    /// Where its match began.
    start: usize,
    /// Where its groups began and ended, with the largest number for one that did not.
    /// `None` for an instruction that takes no character: it is noted as reached, and
    /// stepped over.
    groups: Option<Rc<Vec<usize>>>,
}

/// The ways that are open at one place of the text, the preferred first, each
/// instruction once.
struct Threads {
    open: Vec<Thread>,
    /// For each instruction, where in `open` it may stand.
    place: Vec<u32>,
}

impl Threads {
    fn new(insts: usize) -> Self {
        Self {
            open: Vec::new(),
            place: vec![0; insts],
        }
    }

    fn has(&self, pc: u32) -> bool {
        self.open
            .get(self.place[pc as usize] as usize)
            .is_some_and(|thread| thread.pc == pc)
    }

    fn put(&mut self, thread: Thread) {
        self.place[thread.pc as usize] = self.open.len() as u32;
        self.open.push(thread);
    }
}

const UNSET: usize = usize::MAX;

/// A match: where it begins and ends in the text, and where each of its groups does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Found {
    pub(crate) start: usize,
    pub(crate) end: usize,
    groups: Rc<Vec<usize>>,
}

impl Found {
    /// Where a group begins and ends, by its number from 1, where the group took part.
    pub(crate) fn span(&self, number: usize) -> Option<(usize, usize)> {
        let (from, to) = (
            *self.groups.get(2 * (number - 1))?,
            *self.groups.get(2 * (number - 1) + 1)?,
        );
        (from != UNSET && to != UNSET).then_some((from, to))
    }

    /// The text of a group, by its number from 1, where the group took part.
    pub(crate) fn group<'t>(&self, text: &'t str, number: usize) -> Option<&'t str> {
        self.span(number).map(|(from, to)| &text[from..to])
    }
}

/// What a use of a pattern has looked at, so that it is counted as it goes.
#[derive(Default)]
pub(crate) struct Looked {
    bytes: u64,
    counted: u64,
}

impl Looked {
    /// A use begins, and counts one block of a text before anything is made for it: the
    /// pattern is gone through for an empty text, and for a match that ends where the
    /// text begins, as well.
    fn begun(size: u64, work: &mut Work) -> Fallible<Self> {
        work.count(size)?;
        Ok(Self {
            bytes: 0,
            counted: 1,
        })
    }

    /// Counts the bytes that were looked at since the last count: the units of the
    /// text, which are one for an empty text, times the size of the pattern.
    ///
    /// Where the units end among them, each block of the text is counted by itself. So a
    /// match that passes the limit has counted the same, however much of the text was
    /// looked at in one go: the automaton takes more at once than the ways do, and which
    /// of the two looks is a matter of what the pattern was asked before.
    #[inline]
    fn count(&mut self, bytes: usize, size: u64, work: &mut Work) -> Fallible<()> {
        self.bytes += bytes as u64;
        // The blocks that they begin, and one where there are none.
        let blocks = self.bytes.saturating_sub(1) / 64 + 1;
        if blocks > self.counted {
            let units = (blocks - self.counted).saturating_mul(size);
            if !work.is_free_for(units) {
                return self.count_each(blocks, size, work);
            }
            work.count(units)?;
            self.counted = blocks;
        }
        Ok(())
    }

    /// Counts up to a block, one block after another.
    #[cold]
    fn count_each(&mut self, blocks: u64, size: u64, work: &mut Work) -> Fallible<()> {
        while self.counted < blocks {
            work.count(size)?;
            self.counted += 1;
        }
        Ok(())
    }
}

/// What a use begins with that finds no automaton.
enum Anew {
    /// One was made.
    Made(Box<Automaton>, Looked),
    /// The matcher looked at the text.
    Found(bool),
}

impl Pattern {
    fn look(look: Look, text: &str, at: usize) -> bool {
        let before = || text[..at].chars().next_back();
        let after = || text[at..].chars().next();
        match look {
            Look::Start => at == 0,
            Look::End => at == text.len(),
            Look::LineStart => at == 0 || text.as_bytes()[at - 1] == b'\n',
            Look::LineEnd => at == text.len() || text.as_bytes()[at] == b'\n',
            Look::WordEdge => before().is_some_and(is_word) != after().is_some_and(is_word),
            Look::NotWordEdge => before().is_some_and(is_word) == after().is_some_and(is_word),
        }
    }

    /// Whether the pattern is found anywhere in a text.
    pub fn found(&self, text: &str, work: &mut Work) -> Fallible<bool> {
        let (mut automaton, mut looked) = match self.held.take() {
            // Nothing is to be made, and the automaton counts its first block itself.
            Some(automaton) => (automaton, Looked::default()),
            None => match self.found_anew(text, work)? {
                Anew::Found(found) => return Ok(found),
                Anew::Made(automaton, looked) => (automaton, looked),
            },
        };
        let mut counted = 0;
        let found = automaton.found(text, |to| {
            let bytes = to - counted;
            counted = to;
            looked.count(bytes, self.size, work)
        });
        let found = match found {
            Ok(Some(found)) => Ok(found),
            Ok(None) => {
                drop(automaton);
                self.held.gave_up();
                // What was counted is not counted again.
                looked.bytes = 0;
                return self.found_by_ways(text, &mut looked, work);
            }
            Err(failure) => Err(failure),
        };
        // It has grown by this text whether or not the units were enough for the whole.
        self.held.put(automaton);
        if CHECKS && let Ok(found) = found {
            self.same_by_ways(text, found, looked.bytes);
        }
        found
    }

    /// Where there is no automaton: one that is made now, where it is due, and else what
    /// the matcher finds. A use counts its first block before anything is made for it.
    #[inline(never)]
    fn found_anew(&self, text: &str, work: &mut Work) -> Fallible<Anew> {
        let mut looked = Looked::begun(self.size, work)?;
        if self.held.is_due(text.len())
            && let Some(automaton) = Automaton::new(self.code())
        {
            return Ok(Anew::Made(Box::new(automaton), looked));
        }
        self.found_by_ways(text, &mut looked, work).map(Anew::Found)
    }

    fn found_by_ways(&self, text: &str, looked: &mut Looked, work: &mut Work) -> Fallible<bool> {
        let found = Machine::new(self).search(text, 0, false, true, looked, work)?;
        Ok(found.is_some())
    }

    /// Holds what the automaton said, and how many bytes it looked at, against the
    /// matcher.
    fn same_by_ways(&self, text: &str, found: bool, bytes: u64) {
        let mut work = Work::new(None, Limits::default());
        let mut looked = Looked {
            bytes: 0,
            counted: 1,
        };
        let by_ways = Machine::new(self).search(text, 0, false, true, &mut looked, &mut work);
        if let Ok(by_ways) = by_ways {
            assert_eq!(
                (found, bytes),
                (by_ways.is_some(), looked.bytes),
                "the automaton and the ways differ on {text:?}"
            );
        }
    }

    /// The first match in a text.
    pub(crate) fn first_in(&self, text: &str, work: &mut Work) -> Fallible<Option<Found>> {
        let mut looked = Looked::begun(self.size, work)?;
        Machine::new(self).search(text, 0, true, false, &mut looked, work)
    }

    /// Every match in a text, one after another. An empty match that stands directly
    /// after the match before it is left out.
    pub(crate) fn all_in(
        &self,
        text: &str,
        with_groups: bool,
        work: &mut Work,
    ) -> Fallible<Vec<Found>> {
        let mut all = Vec::new();
        let mut looked = Looked::begun(self.size, work)?;
        let mut machine = Machine::new(self);
        let (mut at, mut last_end) = (0, None);
        while at <= text.len() {
            let before = looked.bytes;
            let Some(found) = machine.search(text, at, with_groups, false, &mut looked, work)?
            else {
                break;
            };
            let empty = found.end == found.start;
            let directly_after = empty && last_end == Some(found.start);
            last_end = Some(found.end);
            at = if let (true, Some(passed)) = (empty, text[found.end..].chars().next()) {
                // The next search begins one character on, or it would find this again. The
                // character counts as looked at, also where the match was found without it:
                // each search goes through the pattern anew.
                let next = found.end + passed.len_utf8();
                let seen = (looked.bytes - before) as usize;
                looked.count((next - at).saturating_sub(seen), self.size, work)?;
                next
            } else {
                // Behind the end of the text there is nothing to search.
                found.end + usize::from(empty)
            };
            if !directly_after {
                work.list_fits(all.len() + 1)?;
                work.count(1)?;
                all.push(found);
            }
        }
        Ok(all)
    }
}

/// What matches a pattern: the ways that are open at the place of the text that is
/// read, and at the next. It is made once for the searches of one use.
struct Machine<'p> {
    pattern: &'p Pattern,
    code: Rc<Code>,
    now: Threads,
    next: Threads,
    stack: Vec<Thread>,
}

impl<'p> Machine<'p> {
    fn new(pattern: &'p Pattern) -> Self {
        let code = pattern.code();
        let insts = code.insts.len();
        Self {
            pattern,
            code,
            now: Threads::new(insts),
            next: Threads::new(insts),
            stack: Vec::new(),
        }
    }

    /// Puts a way into the ways that are open at a place of the text, with every way
    /// that follows from it without a character, the preferred first.
    fn open(
        code: &Code,
        threads: &mut Threads,
        stack: &mut Vec<Thread>,
        thread: Thread,
        text: &str,
        at: usize,
        with_groups: bool,
    ) {
        stack.push(thread);
        while let Some(mut thread) = stack.pop() {
            if threads.has(thread.pc) {
                continue;
            }
            let pc = thread.pc;
            let reached = |threads: &mut Threads| {
                threads.put(Thread {
                    pc,
                    start: 0,
                    groups: None,
                })
            };
            match code.insts[pc as usize] {
                Inst::Jump(to) => {
                    reached(threads);
                    thread.pc = to;
                    stack.push(thread);
                }
                Inst::Split(first, second) => {
                    reached(threads);
                    stack.push(Thread {
                        pc: second,
                        ..thread.clone()
                    });
                    thread.pc = first;
                    stack.push(thread);
                }
                Inst::Save(slot) => {
                    reached(threads);
                    if with_groups && let Some(groups) = &mut thread.groups {
                        Rc::make_mut(groups)[slot as usize] = at;
                    }
                    thread.pc = pc + 1;
                    stack.push(thread);
                }
                Inst::Look(look) => {
                    reached(threads);
                    if Pattern::look(look, text, at) {
                        thread.pc = pc + 1;
                        stack.push(thread);
                    }
                }
                _ => threads.put(thread),
            }
        }
    }

    /// The first match in a text from a place of it: the one that begins first, and of
    /// those the one that the pattern prefers. With `only_whether`, it ends at the
    /// first match that it meets.
    ///
    /// The bytes that it looks at are counted as it goes: from where it begins to where
    /// no way of matching is left, and to the end of the text where it finds nothing.
    fn search(
        &mut self,
        text: &str,
        from: usize,
        with_groups: bool,
        only_whether: bool,
        looked: &mut Looked,
        work: &mut Work,
    ) -> Fallible<Option<Found>> {
        let pattern = self.pattern;
        let code = &*self.code;
        let unset = Rc::new(vec![
            UNSET;
            if with_groups { 2 * pattern.groups } else { 0 }
        ]);
        self.now.open.clear();
        let mut found: Option<Found> = None;
        let (mut at, mut counted) = (from, from);
        // Counts the text up to a place of it.
        let mut look_to = |to: usize, counted: &mut usize| {
            let bytes = to - *counted;
            *counted = to;
            looked.count(bytes, pattern.size, work)
        };
        loop {
            if found.is_none() {
                if self.now.open.is_empty() {
                    // No way is open: a match begins at the start of the text, where
                    // the pattern says so, and with its first character, where it has
                    // one. What lies between is looked at and stepped over.
                    let skip = match code.first {
                        _ if code.at_start && at > 0 => None,
                        Some(first) => text[at..].find(first),
                        None => Some(0),
                    };
                    match skip {
                        Some(skip) => at += skip,
                        None => {
                            look_to(text.len(), &mut counted)?;
                            return Ok(None);
                        }
                    }
                }
                // A match may begin here, after every way that began before.
                let start = Thread {
                    pc: 0,
                    start: at,
                    groups: Some(unset.clone()),
                };
                Self::open(
                    code,
                    &mut self.now,
                    &mut self.stack,
                    start,
                    text,
                    at,
                    with_groups,
                );
            }
            let character = text[at..].chars().next();
            let after = at + character.map_or(0, char::len_utf8);
            self.next.open.clear();
            for thread in &self.now.open {
                let Some(groups) = &thread.groups else {
                    continue;
                };
                let takes = match (code.insts[thread.pc as usize], character) {
                    (Inst::Match, _) => {
                        found = Some(Found {
                            start: thread.start,
                            end: at,
                            groups: groups.clone(),
                        });
                        // The ways after this one are those that the pattern likes less.
                        break;
                    }
                    (_, None) => false,
                    (inst, Some(character)) => code.takes(inst, character),
                };
                if takes {
                    let on = Thread {
                        pc: thread.pc + 1,
                        start: thread.start,
                        groups: Some(groups.clone()),
                    };
                    Self::open(
                        code,
                        &mut self.next,
                        &mut self.stack,
                        on,
                        text,
                        after,
                        with_groups,
                    );
                }
            }
            std::mem::swap(&mut self.now, &mut self.next);
            // It ends where the text does, and where a match is found and no way that
            // the pattern likes better is still open.
            let done = found.is_some() && (only_whether || self.now.open.is_empty());
            if done || character.is_none() {
                break;
            }
            at = after;
            look_to(at, &mut counted)?;
        }
        look_to(if found.is_some() { at } else { text.len() }, &mut counted)?;
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn free() -> Work {
        Work::new(None, Limits::default())
    }

    fn pattern(text: &str) -> Pattern {
        Pattern::new(text).unwrap_or_else(|error| panic!("{text}: {error:?}"))
    }

    /// The first match of a pattern in a text, with its groups: `match|group|group`,
    /// and `-` for a group that took no part.
    fn first(of: &str, text: &str) -> Option<String> {
        let pattern = pattern(of);
        let found = pattern.first_in(text, &mut free()).unwrap()?;
        let mut shown = text[found.start..found.end].to_owned();
        for number in 1..=pattern.groups() {
            shown.push('|');
            shown.push_str(found.group(text, number).unwrap_or("-"));
        }
        Some(shown)
    }

    fn found(of: &str, text: &str) -> bool {
        pattern(of).found(text, &mut free()).unwrap()
    }

    fn all(of: &str, text: &str) -> Vec<String> {
        let found = pattern(of).all_in(text, false, &mut free()).unwrap();
        found
            .iter()
            .map(|found| text[found.start..found.end].to_owned())
            .collect()
    }

    #[test]
    fn what_a_pattern_finds() {
        assert!(found(r"^/srv/\w+/", "/srv/app/api"));
        assert!(!found(r"^/srv/\w+/", "/home/srv/app/"));
        assert!(found(r#"\"hi\""#, r#"say "hi""#));
        assert!(found("", ""));
        assert!(found("", "abc"));
        assert_eq!(first("a+", "caaat").as_deref(), Some("aaa"));
        assert_eq!(first("a+?", "caaat").as_deref(), Some("a"));
        assert_eq!(first("a*", "caaat").as_deref(), Some(""));
        assert_eq!(first("a|ab", "abc").as_deref(), Some("a"));
        assert_eq!(first("ab|a", "abc").as_deref(), Some("ab"));
        assert_eq!(
            first("(a|ab)(c|bcd)", "abcd").as_deref(),
            Some("abcd|a|bcd")
        );
        assert_eq!(first("(a+)(b)?", "aac").as_deref(), Some("aa|aa|-"));
        assert_eq!(
            first(r"(\d+)-(\d+)", "at 10-20 and 3-4").as_deref(),
            Some("10-20|10|20")
        );
        assert_eq!(
            first(r"(?P<year>\d{4})-(?<month>\d\d)", "on 2026-11-30").as_deref(),
            Some("2026-11|2026|11")
        );
        assert_eq!(first("(?:a|b)+", "xabbay").as_deref(), Some("abba"));
        assert_eq!(first("(a|b)*c", "abac").as_deref(), Some("abac|a"));
        assert_eq!(first("x*", "").as_deref(), Some(""));
        assert_eq!(first("a.c", "a\nc abc").as_deref(), Some("abc"));
        assert_eq!(first("(?s)a.c", "a\nc abc").as_deref(), Some("a\nc"));
        assert_eq!(first("^b", "a\nb"), None);
        assert_eq!(first("(?m)^b$", "a\nb\nc").as_deref(), Some("b"));
        assert_eq!(first(r"a$", "a\n"), None);
        assert_eq!(first(r"\Aa\z", "a").as_deref(), Some("a"));
        assert_eq!(first(r"\bcat\b", "concat cat").as_deref(), Some("cat"));
        assert_eq!(first(r"\Bcat", "concat cat").as_deref(), Some("cat"));
        assert_eq!(first("(?i)straSSe", "STRASSE").as_deref(), Some("STRASSE"));
        assert_eq!(first("(?i)[a-c]+", "xABCd").as_deref(), Some("ABC"));
        assert_eq!(first("(?i)é", "É").as_deref(), Some("É"));
        assert_eq!(first("a(?i)b|c", "aB C").as_deref(), Some("aB"));
        assert_eq!(first("a(?i:b)c", "aBC"), None);
        assert_eq!(first("(?i)a(?-i)b", "Ab").as_deref(), Some("Ab"));
        assert_eq!(first("(?i)a(?-i)b", "AB"), None);
        assert_eq!(first(r"[^\d\s]+", "12 ab_ 3").as_deref(), Some("ab_"));
        assert_eq!(first(r"[\]\-a]+", "x]-ay").as_deref(), Some("]-a"));
        assert_eq!(first("[]a]+", "x]ay").as_deref(), Some("]a"));
        assert_eq!(first("[a-]+", "x-ay").as_deref(), Some("-a"));
        assert_eq!(
            first("[[:alpha:][:digit:]]+", "- a1b2 -").as_deref(),
            Some("a1b2")
        );
        assert_eq!(first("[[:^alpha:]]+", "ab12cd").as_deref(), Some("12"));
        assert_eq!(first(r"\pL+", "12 naïve 3").as_deref(), Some("naïve"));
        assert_eq!(first(r"\p{N}+", "x ٣٤ y").as_deref(), Some("٣٤"));
        assert_eq!(first(r"\PL+", "ab 12 cd").as_deref(), Some(" 12 "));
        assert_eq!(first(r"[\pL\d]+", "- né12 -").as_deref(), Some("né12"));
        assert_eq!(
            first(r"\pZ+", "x \u{a0}\u{3000}y").as_deref(),
            Some(" \u{a0}\u{3000}")
        );
        for turned in [r"\PZ+", r"\P{Z}+", r"\p{^Z}+", r"[^\pZ]+", r"[\PZ]+"] {
            assert_eq!(
                first(turned, " a\tb c").as_deref(),
                Some("a\tb"),
                "{turned}"
            );
        }
        assert_eq!(first(r"\P{^Z}+", "a b").as_deref(), Some(" "));
        // These go by ASCII, as in RE2, and `split` and `trim` do not.
        for ascii in [r"\s", r"\d", r"\w"] {
            assert_eq!(first(ascii, "\u{a0}\u{3000}٣é"), None, "{ascii}");
        }
        assert_eq!(
            first(r"[\s\pZ]+", "a\t\u{a0}\u{3000}\nb").as_deref(),
            Some("\t\u{a0}\u{3000}\n")
        );
        // The categories Zs, Zl and Zp, and no end of a line and no tab.
        let every: String = ('\0'..=char::MAX).collect();
        let found = all(r"\pZ", &every);
        let all: Vec<u32> = found
            .iter()
            .flat_map(|c| c.chars())
            .map(u32::from)
            .collect();
        let mut wanted = vec![0x20, 0xa0, 0x1680];
        wanted.extend(0x2000..=0x200a);
        wanted.extend([0x2028, 0x2029, 0x202f, 0x205f, 0x3000]);
        assert_eq!((all.len(), all), (19, wanted));
        assert_eq!(
            first(r"\x41\x{1F600}\101\0", "A😀A\0").as_deref(),
            Some("A😀A\0")
        );
        assert_eq!(first(r"\Qa.b*\E+", "a.b**").as_deref(), Some("a.b**"));
        assert_eq!(first(r"\Qa.b", "xa.b").as_deref(), Some("a.b"));
        assert_eq!(first("a{2}", "aaaa").as_deref(), Some("aa"));
        assert_eq!(first("a{2,}", "aaaa").as_deref(), Some("aaaa"));
        assert_eq!(first("a{2,3}", "aaaa").as_deref(), Some("aaa"));
        assert_eq!(first("a{2,3}?", "aaaa").as_deref(), Some("aa"));
        assert_eq!(first("a{0}b", "ab").as_deref(), Some("b"));
        assert_eq!(first("(ab){2}", "ababab").as_deref(), Some("abab|ab"));
        // A curly bracket that begins no count stands for itself.
        assert_eq!(first("a{,2}", "a{,2}").as_deref(), Some("a{,2}"));
        assert_eq!(first("{a}", "{a}").as_deref(), Some("{a}"));
        assert_eq!(first("a{1", "a{1").as_deref(), Some("a{1"));
        // A group that matches nothing, as often as it comes, ends.
        assert_eq!(first("(a*)*b", "aab").as_deref(), Some("aab|aa"));
        assert_eq!(first("(|a)+", "aa").as_deref(), Some("|"));
        assert_eq!(first("(a|b)*?c|(d)", "abd").as_deref(), Some("d|-|d"));
    }

    /// Every character that has another of its fold, by that fold.
    fn folds() -> std::collections::BTreeMap<char, Vec<char>> {
        let mut folds = std::collections::BTreeMap::<char, Vec<char>>::new();
        for character in (0..=char::MAX as u32).filter_map(char::from_u32) {
            let fold = folded(character);
            if fold != character {
                folds
                    .entry(fold)
                    .or_insert_with(|| vec![fold])
                    .push(character);
            }
        }
        folds
    }

    #[test]
    fn the_odd_characters_are_those_of_the_standard_library() {
        let folds = folds();
        let mut odd = Vec::new();
        for (fold, group) in &folds {
            for character in group {
                // What makes a class and a character alone take the same: every form
                // of a character has the fold of the character.
                assert_eq!(folded(lower(*character)), *fold);
                assert_eq!(folded(upper(*character)), *fold);
                assert_eq!(folded(*fold), *fold);
                let reached = |from: &char| {
                    [*from, lower(*from), upper(*from), folded(*from)].contains(character)
                };
                if !group.iter().all(reached) {
                    odd.push(*character);
                }
            }
        }
        odd.sort_unstable();
        assert_eq!(odd, ODD, "the table `ODD` follows the standard library");
    }

    #[test]
    fn a_class_takes_what_a_character_alone_takes_where_case_does_not_count() {
        let class = |ranges: &[(char, char)], turned: bool| {
            let mut set = Set::of(ranges, false);
            set.close(true);
            Class {
                set,
                turned,
                fold: true,
            }
        };
        let folds = folds();
        // Texts to try against each: its own group, and characters of others.
        let others = [
            'a', 'K', 's', 'ſ', 'é', 'Σ', 'ς', '\u{212a}', '\u{1e9e}', '1', ' ',
        ];
        for group in folds.values() {
            for written in group {
                let (alone, range) = (
                    class(&[(*written, *written)], false),
                    class(&[('\0', *written), (*written, char::MAX)], true),
                );
                for character in group.iter().chain(&others) {
                    let same = folded(*character) == folded(*written);
                    assert_eq!(alone.takes(*character), same, "{written:?} {character:?}");
                    // And a class that is turned round takes none of them: it holds
                    // every character, and so every fold.
                    assert!(!range.takes(*character));
                }
            }
        }
        // A range holds the fold of each character in it.
        for (of, text, wanted) in [
            ("(?i)s", "ſ", true),
            ("(?i)[s]", "ſ", true),
            ("(?i)[ſ]", "s", true),
            ("(?i)[ſ]", "S", true),
            ("(?i)ſ", "S", true),
            ("(?i)[a-z]", "ſ", true),
            ("(?i)[A-Z]", "ſ", true),
            ("(?i)k", "\u{212a}", true),
            ("(?i)[k]", "\u{212a}", true),
            ("(?i)[K]", "\u{212a}", true),
            ("(?i)[A-Z]", "\u{212a}", true),
            ("(?i)[\u{212a}]", "k", true),
            ("(?i)[\u{2100}-\u{2200}]", "K", true),
            ("(?i)[\u{2100}-\u{2200}]", "å", true),
            ("(?i)[^s]", "ſ", false),
            ("(?i)[^a-z]", "\u{212a}", false),
            ("(?i)[^k]", "ſ", true),
            ("[s]", "ſ", false),
            ("[A-Z]", "\u{212a}", false),
            // A class that an escape names, and the same turned round.
            (r"(?i)\w", "ſ", true),
            (r"(?i)[\w]", "\u{212a}", true),
            (r"(?i)\W", "ſ", false),
            (r"(?i)[\W]", "ſ", false),
            (r"(?i)[^\w]", "ſ", false),
            (r"(?i)[\W]", "s", false),
            (r"(?i)[\W]", "-", true),
            (r"(?i)[[:^alpha:]]", "\u{212a}", false),
            (r"(?i)[[:upper:]]", "a", true),
            (r"\w", "ſ", false),
            (r"\W", "ſ", true),
            (r"[\W]", "ſ", true),
        ] {
            assert_eq!(found(of, text), wanted, "{of} in {text:?}");
        }
    }

    #[test]
    fn a_class_of_what_two_others_do_not_hold() {
        // Every character that is no digit, or is no character of a word: all but the
        // digits, which are both.
        assert_eq!(all(r"[\D\W]+", "ab 12_c"), ["ab ", "_c"]);
        assert_eq!(all(r"[^\D\W]+", "ab 12_c"), ["12"]);
        // No character is a digit and a space, so this is every character.
        assert_eq!(all(r"[\D\S]+", "a 1"), ["a 1"]);
        assert_eq!(all(r"[\S\d ]+", "a 1\tb"), ["a 1", "b"]);
        assert_eq!(all(r"[[:^alpha:][:^digit:]]+", "a1 "), ["a1 "]);
        assert_eq!(all(r"[[:^alnum:][:^alpha:]]+", "a1 b"), ["1 "]);
        assert_eq!(
            both(&[(1, 5), (8, 9), (20, 30)], &[(0, 1), (4, 8), (25, 40)]),
            [(1, 1), (4, 5), (8, 8), (25, 30)]
        );
        assert!(both(&[(1, 5)], &[]).is_empty());
    }

    #[test]
    fn every_match_of_a_text() {
        assert_eq!(all(r"\d+", "a1b22c333"), ["1", "22", "333"]);
        assert_eq!(all("a", "aaa"), ["a", "a", "a"]);
        assert_eq!(all("x*", "axb"), ["", "x", ""]);
        assert_eq!(all("", "ab"), ["", "", ""]);
        assert_eq!(all("", "né"), ["", "", ""]);
        assert_eq!(all("a|", "ba"), ["", "a"]);
        assert_eq!(all(r"\b", "ab cd"), ["", "", "", ""]);
        assert_eq!(all("(?m)^", "a\nb\n"), ["", "", ""]);
        assert_eq!(all("^a", "aaa"), ["a"]);
        assert!(all("b", "aaa").is_empty());
        assert!(all("b", "").is_empty());
    }

    #[test]
    fn what_is_no_pattern() {
        let error = |text: &str| Pattern::new(text).expect_err(text);
        assert_eq!(error("a(b").at, 1);
        assert_eq!(error("a)b").at, 1);
        assert_eq!(error("*a").at, 0);
        assert_eq!(error("a**").at, 2);
        assert_eq!(error("a+*").at, 2);
        assert_eq!(error("a{2}{3}").at, 4);
        assert_eq!(error("a{2}*").at, 4);
        assert_eq!(error("a|*").at, 2);
        assert_eq!(error("(?i)*").at, 0);
        assert_eq!(error("[a").at, 0);
        assert_eq!(error("[z-a]").at, 1);
        assert_eq!(error("[[:nope:]]").at, 1);
        assert_eq!(error(r"a\").at, 1);
        assert_eq!(error(r"\C").at, 0);
        assert_eq!(error(r"\1").at, 0);
        assert_eq!(error(r"(a)\1").at, 3);
        assert_eq!(error(r"\y").at, 0);
        assert_eq!(error(r"\pS").at, 0);
        assert_eq!(error(r"\p{Greek}").at, 0);
        assert_eq!(error(r"\xZZ").at, 0);
        assert_eq!(error(r"\x{110000}").at, 0);
        assert_eq!(error(r"\x{D800}").at, 0);
        assert_eq!(error("(?=a)").at, 0);
        assert_eq!(error("(?!a)").at, 0);
        assert_eq!(error("(?<=a)b").at, 0);
        assert_eq!(error("(?<!a)b").at, 0);
        assert_eq!(error("(?U)a").at, 0);
        assert_eq!(error("(?P<>a)").at, 0);
        assert_eq!(error("(?P=n)").at, 0);
        assert_eq!(error("a{1001}").at, 1);
        assert_eq!(error("a{2,1001}").at, 1);
        assert_eq!(error("a{3,2}").at, 1);
        assert_eq!(error(&("(".repeat(65) + &")".repeat(65))).at, 64);
        assert!(Pattern::new(&("(".repeat(64) + &")".repeat(64))).is_ok());
    }

    #[test]
    fn the_size_of_a_pattern() {
        for (text, size) in [
            ("", 0),
            ("abc", 3),
            (r"^/srv/\w+/", 9),
            ("[a-z0-9_]", 1),
            (r"\d\x{1F600}\pL", 3),
            ("a|b", 3),
            ("(a)", 3),
            ("(?:a)", 5),
            ("(?i)a", 5),
            ("(?P<n>a)", 8),
            ("a*", 2),
            ("a+?", 3),
            ("a{3}", 3),
            ("a{2,5}", 5),
            ("a{2,}", 2),
            ("a{0}", 0),
            ("a{3}?", 4),
            ("(ab){3}", 12),
            ("(a{10}){10}", 120),
            (r"\Qa.b\E", 5),
            (r"\Qab\E{3}", 6),
            ("a{,2}", 5),
        ] {
            assert_eq!(pattern(text).size(), size, "{text}");
        }
        assert!(Pattern::new(&"a".repeat(10_000)).is_ok());
        assert_eq!(Pattern::new(&"a".repeat(10_001)).unwrap_err().at, 0);
        assert!(Pattern::new("(a{100}){100}").is_err());
        assert!(Pattern::new("((a{10}){10}){10}b{1000}").is_ok());
        assert!(Pattern::new("(((a{10}){10}){10}){10}").is_err());
    }

    /// Reading a pattern takes as long as its text is, and its instructions are made from
    /// the text again where they were let go. So the text alone gives it a size.
    #[test]
    fn the_size_of_a_pattern_is_one_for_each_sixteen_bytes_at_least() {
        let class = |bytes: usize| format!("[{}]", "a".repeat(bytes - 2));
        for (bytes, size) in [(3, 1), (31, 1), (32, 2), (47, 2), (48, 3), (1_600, 100)] {
            assert_eq!(pattern(&class(bytes)).size(), size, "{bytes} bytes");
        }
        // What has the larger size by its characters keeps it.
        assert_eq!(pattern(&"ab".repeat(100)).size(), 200);
        assert_eq!(pattern(&(class(160) + "{50}")).size(), 50);
        assert_eq!(pattern(&(class(160) + "{5}")).size(), 10);
        // Bytes are counted, and not characters.
        assert_eq!(pattern(&format!("[{}]", "\u{6587}".repeat(10))).size(), 2);

        assert_eq!(pattern(&class(160_015)).size(), MOST_SIZE);
        let error = Pattern::new(&class(160_016)).unwrap_err();
        assert_eq!(error.at, 0);
        assert_eq!(
            error.message,
            "the size of the pattern is 10001, and the most is 10000: each 16 bytes of its text \
             count as one at least"
        );
        // It is refused by its length, before it is read.
        assert_eq!(
            Pattern::new(&"(".repeat(200_000)).unwrap_err().message,
            "the size of the pattern is 12500, and the most is 10000: each 16 bytes of its text \
             count as one at least"
        );
    }

    #[test]
    fn what_a_pattern_of_one_pass_has_not_is_told_with_the_way_to_write_it() {
        let ahead = "a group that looks ahead is not of this syntax";
        let behind = "a group that looks behind is not of this syntax";
        let back = "a pattern cannot ask for what a group took before";
        for (text, at, message, what) in [
            ("a(?=b)", 1, ahead, Outside::Ahead),
            ("a(?!b)", 1, ahead, Outside::NotAhead),
            ("(?<=a)b", 0, behind, Outside::Behind),
            ("(?<!a)b", 0, behind, Outside::NotBehind),
            (r"(a)\1", 3, back, Outside::Back),
            (r"(a)\7", 3, back, Outside::Back),
            (r"(a)\8", 3, back, Outside::Back),
            (r"(a)\9", 3, back, Outside::Back),
            ("(?P<n>a)(?P=n)", 8, back, Outside::Back),
            (r"(?<n>a)\k<n>", 7, back, Outside::Back),
            (r"(a)\g{1}", 3, back, Outside::Back),
            (r"(a)\g{-1}", 3, back, Outside::Back),
            (r"(a)\g1", 3, back, Outside::Back),
            (r"(a)\g-1", 3, back, Outside::Back),
        ] {
            let error = Pattern::new(text).unwrap_err();
            assert_eq!(error.at, at, "{text}");
            assert_eq!(error.message, message, "{text}");
            assert_eq!(error.hint, Some(what.hint()), "{text}");
        }
        // Each of the five has a way of its own, shown after `: `.
        for (what, way) in [
            (
                Outside::Ahead,
                "match what it looks at as well and take the wanted part as a group, or make it a test of its own with `and` or `where`: ",
            ),
            (
                Outside::NotAhead,
                "match without it and leave matches out with `where`, or match what it looks at as a group that may be missing and keep where it is `none`: ",
            ),
            (
                Outside::Behind,
                "match what it looks at as well and take the wanted part as a group: ",
            ),
            (
                Outside::NotBehind,
                "match what stands before as well and take the wanted part as a group: ",
            ),
            (
                Outside::Back,
                "take the parts as groups and compare them, where the pattern divides a text in one way only: ",
            ),
        ] {
            let (told, shown) = what.hint().split_once(": ").unwrap();
            assert_eq!(format!("{told}: "), way, "{what:?}");
            assert!(shown.contains("re\""), "{what:?}");
        }
        // Nothing else is taken for one of them: these are told, and without a hint.
        for text in [
            "(?Pa)",
            "(?P<=a)",
            "(?P<!a)",
            "(?i=a)",
            "(?i!a)",
            "(?-=a)",
            "(?#a)",
            "(?>a)",
            "a**",
            "(a",
            r"[\1]",
            r"[a\7b]",
            r"[\8]",
            r"[\k]",
            r"[\g{1}]",
            r"(a)\g<1>",
            r"(a)\g",
        ] {
            assert_eq!(Pattern::new(text).unwrap_err().hint, None, "{text}");
        }
        assert_eq!(
            Pattern::new("(?Pa)").unwrap_err().message,
            "after `(?P` stands the name of a group: `(?P<name>…)`"
        );
        // A digit in a class is a character by its number in the syntaxes that take
        // it, and is told so.
        assert_eq!(
            Pattern::new(r"[a\7b]").unwrap_err().message,
            r"`\7` is no escape of this syntax: the character of that number is written `\x07`"
        );
        assert_eq!(first(r"[a\x07b]+", "a\u{7}b").as_deref(), Some("a\u{7}b"));
        assert_eq!(
            Pattern::new(r"(a)\g<1>").unwrap_err().message,
            r"`\g` is no escape of this syntax"
        );
        // More digits of base 8 are the number of a character, as in RE2.
        assert_eq!(first(r"\101\10", "A\u{8}").as_deref(), Some("A\u{8}"));
        // A group with a name is a group still, written in either way.
        assert_eq!(first("(?<n>a)b", "ab").as_deref(), Some("ab|a"));
        assert_eq!(first("(?P<n>a)b", "ab").as_deref(), Some("ab|a"));
    }

    #[test]
    fn a_search_counts_the_text_that_it_looks_at_times_the_size() {
        // A pattern of size 2 on 200 bytes that hold no match: four blocks of 64 bytes.
        let mut work = free();
        assert!(!pattern("ab").found(&"a".repeat(200), &mut work).unwrap());
        assert_eq!(work.units(), 4 * 2);
        // A match that is found early has looked at less.
        let mut work = free();
        assert!(
            pattern("ab")
                .found(&("ab".to_owned() + &"a".repeat(198)), &mut work)
                .unwrap()
        );
        assert_eq!(work.units(), 2);
        // Every match of a text: the text once, and one for each match.
        let mut work = free();
        let text = "a1".repeat(100);
        assert_eq!(
            pattern(r"\d")
                .all_in(&text, false, &mut work)
                .unwrap()
                .len(),
            100
        );
        assert_eq!(work.units(), 4 + 100);
        // An empty match looks at nothing, and the character that is passed over behind
        // it counts: the pattern is gone through anew at each.
        for (of, text, all) in [
            ("b?", "a".repeat(640), 641),
            ("b?", "\u{e9}".repeat(320), 321),
            ("a?b?", "c".repeat(640), 641),
            // An empty match directly after another match is found, and left out.
            ("a*", "ab".repeat(320), 321),
            // A search that has looked at that character already does not count it twice.
            ("(?:abc)?", "ab".repeat(320), 641),
        ] {
            let mut work = free();
            let pattern = pattern(of);
            assert_eq!(pattern.all_in(&text, false, &mut work).unwrap().len(), all);
            let blocks = if of == "(?:abc)?" { 15 } else { 10 };
            assert_eq!(
                work.units(),
                blocks * pattern.size() + all as u64,
                "{of} in {} bytes",
                text.len()
            );
        }
        // At the limit of the place a search ends before it has gone through the text.
        let mut work = Work::new(Some(10), Limits::default());
        assert_eq!(
            pattern("b")
                .all_in(&"a".repeat(6400), false, &mut work)
                .unwrap_err()
                .code
                .as_str(),
            "limit"
        );
        let mut work = Work::new(Some(10), Limits::default());
        assert_eq!(
            pattern("a*b")
                .found(&"a".repeat(6400), &mut work)
                .unwrap_err()
                .code
                .as_str(),
            "limit"
        );
        assert_eq!(work.units(), 12);
    }

    /// The cases of `tests/patterns.jsonl`: what a matcher that goes back and tries
    /// again finds, where the two read a pattern in one way.
    #[test]
    fn what_another_matcher_finds() {
        use crate::json::Json;
        let span = |json: &Json| match json {
            Json::List(ends) => match ends.as_slice() {
                [Json::Int(from), Json::Int(to)] => Some((*from as usize, *to as usize)),
                _ => panic!("{json:?}"),
            },
            _ => None,
        };
        let mut compared = 0;
        for line in include_str!("../tests/patterns.jsonl").lines() {
            let case = Json::read(line).expect(line);
            let (Some(Json::Text(of)), Some(Json::Text(text))) =
                (case.get("pattern"), case.get("text"))
            else {
                panic!("{line}")
            };
            let pattern = pattern(of);
            let expected: Option<Vec<Option<(usize, usize)>>> = match case.get("first") {
                Some(Json::List(spans)) => Some(spans.iter().map(span).collect()),
                _ => None,
            };
            let found = pattern.first_in(text, &mut free()).unwrap().map(|found| {
                let groups = (1..=pattern.groups()).map(|number| found.span(number));
                std::iter::once(Some((found.start, found.end)))
                    .chain(groups)
                    .collect::<Vec<_>>()
            });
            assert_eq!(found, expected, "the first match: {line}");
            assert_eq!(
                pattern.found(text, &mut free()).unwrap(),
                expected.is_some(),
                "whether it is found: {line}"
            );
            if let Some(Json::List(all)) = case.get("all") {
                let expected: Vec<(usize, usize)> = all.iter().filter_map(span).collect();
                let found: Vec<(usize, usize)> = pattern
                    .all_in(text, false, &mut free())
                    .unwrap()
                    .iter()
                    .map(|found| (found.start, found.end))
                    .collect();
                assert_eq!(found, expected, "every match: {line}");
            }
            compared += 1;
        }
        assert_eq!(compared, 3000);
    }

    #[test]
    fn a_pattern_that_another_matcher_tries_again_and_again() {
        // Each of these doubles the time of a matcher that tries again with each
        // character more. Here the time is that of the text times the pattern.
        let text = "a".repeat(5_000);
        assert!(!found("(a*)*b", &text));
        assert!(!found("(a|aa)+b", &text));
        assert!(!found("(a+)+$b", &text));
        assert!(found(
            &("a?".repeat(200) + &"a".repeat(200)),
            &"a".repeat(200)
        ));
        assert!(!found("(x+x+)+y", &"x".repeat(5_000)));
        // The largest pattern on a text of some length.
        let wide = pattern(&("(?:a?){1000}".to_owned() + &"a".repeat(1_000)));
        assert!(wide.found(&"a".repeat(1_500), &mut free()).unwrap());
    }

    /// Texts of some characters, each time the same ones.
    fn texts(of: &str, count: usize, length: usize) -> Vec<String> {
        let characters: Vec<char> = of.chars().collect();
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state as usize
        };
        (0..count)
            .map(|_| {
                let length = next() % (length + 1);
                (0..length)
                    .map(|_| characters[next() % characters.len()])
                    .collect()
            })
            .collect()
    }

    /// What the automaton of a pattern says of a text, how many bytes it looked at, and
    /// that the ways say the same.
    fn by_both(pattern: &Pattern, automaton: &mut Automaton, text: &str) -> bool {
        let mut looked = 0;
        let found = automaton.found(text, |to| {
            assert!(to >= looked, "it goes on");
            looked = to;
            Ok(())
        });
        let Some(found) = found.expect("nothing counts") else {
            return pattern.first_in(text, &mut free()).unwrap().is_some();
        };
        pattern.same_by_ways(text, found, looked as u64);
        assert_eq!(
            found,
            pattern.first_in(text, &mut free()).unwrap().is_some()
        );
        found
    }

    #[test]
    fn the_automaton_says_what_the_ways_say() {
        let texts = texts(
            "aaabbbccAB_1- \n\n.\u{e9}\u{6587}\u{4ef6}\u{1f600}\u{212a}k",
            400,
            90,
        );
        for of in [
            "abc",
            "a+b",
            "(a|b)*c",
            "^a",
            "a$",
            "^$",
            "",
            "a*",
            "(?m)^a",
            "(?m)b$",
            "(?m)^$",
            "(?m)^b+$",
            r"\bab\b",
            r"\Ba\B",
            r"a\b",
            r"\b",
            r"^\b",
            r"a.*b.{3}c",
            r"(?s)a.*\n.*b",
            r"[^a-c]{4}",
            r"\w+-\w+",
            r"(?i)KA",
            r"(?i)[^k]b",
            "\u{6587}.",
            "[\u{4e00}-\u{9fff}]{2}",
            "[^\\x00-\\x7f]a",
            r"^(a|ab)(c|bcd)*",
            r"(a?){3}a{3}",
            r"\A[a-cA_1-]{1,3}\z",
        ] {
            let pattern = pattern(of);
            // One that goes on from text to text, and one that begins with each.
            let mut kept = Automaton::new(pattern.code()).expect("an automaton");
            let mut found = 0;
            for text in &texts {
                let says = by_both(&pattern, &mut kept, text);
                let mut new = Automaton::new(pattern.code()).expect("an automaton");
                assert_eq!(says, by_both(&pattern, &mut new, text), "{of} in {text:?}");
                found += usize::from(says);
            }
            assert!(found > 0, "{of} is in none of the texts");
        }
    }

    #[test]
    fn an_automaton_keeps_a_bounded_number_of_states() {
        // Which of the last twenty characters were an `a`: a million states.
        let many = pattern("a.{20}c");
        let mut automaton = Automaton::new(many.code()).expect("an automaton");
        for text in texts("ab", 20, 3_000) {
            assert!(!by_both(&many, &mut automaton, &text));
            assert!(by_both(
                &many,
                &mut automaton,
                &(text + "abbbbbbbbbbbbbbbbbbbbc")
            ));
        }
        let (states, let_go) = automaton.kept();
        assert!(states <= 256 && let_go > 20, "{states}, {let_go}");
        // States of many ways each are let go sooner.
        let wide = pattern("a.{20}c|(?:[ab]?){900}d");
        let mut automaton = Automaton::new(wide.code()).expect("an automaton");
        for text in texts("ab", 4, 300) {
            assert!(!by_both(&wide, &mut automaton, &text));
            assert!(automaton.held() <= 1 << 16, "{}", automaton.held());
            assert!(by_both(&wide, &mut automaton, &(text + "d")));
        }
        let (states, let_go) = automaton.kept();
        assert!(states < 100 && let_go > 0, "{states}, {let_go}");
    }

    #[test]
    fn what_a_state_says_at_the_end_goes_with_it() {
        // Whether the last character but twenty is an `a`: each state says its own at the
        // end, and there are more of them than are kept.
        let ends = pattern("a.{20}$");
        let mut automaton = Automaton::new(ends.code()).expect("an automaton");
        let mut found = 0;
        for text in texts("ab", 200, 60) {
            // The second time every state is known, and what it said is.
            let once = by_both(&ends, &mut automaton, &text);
            assert_eq!(by_both(&ends, &mut automaton, &text), once, "{text}");
            found += usize::from(once);
        }
        assert!((50..150).contains(&found), "{found}");
        assert!(automaton.kept().1 > 5, "{:?}", automaton.kept());
        // The way to the end of an empty text takes room as well, and it is told.
        let many = pattern("a|b|c|d|e|f|g|h|i|j");
        let mut automaton = Automaton::new(many.code()).expect("an automaton");
        let before = automaton.settled();
        assert!(!by_both(&many, &mut automaton, ""));
        assert!(automaton.bytes() > before && automaton.has_grown());
        automaton.settled();
        assert!(!by_both(&many, &mut automaton, ""));
        assert!(!automaton.has_grown());
    }

    /// A pattern that is held with others, whose automaton is made at the first use.
    fn held_with(together: &Together, of: &str) -> Pattern {
        let mut pattern = pattern(of);
        pattern.hold_within(together);
        pattern.held.due_now();
        pattern
    }

    #[test]
    fn a_pattern_holds_nothing_before_it_is_used() {
        let long = pattern("(?:a{1000}){9}");
        assert_eq!(long.held.has(), (false, false));
        assert_eq!(long.held.together().bytes(), 0);
        // What asks for more than whether it is found needs no automaton.
        assert!(long.first_in("b", &mut free()).unwrap().is_none());
        assert_eq!(long.held.has(), (true, false));
        // Nine thousand instructions, and the room that they lie in is counted.
        assert!(long.held.bytes() >= 9_000 * size_of::<Inst>());
        assert_eq!(long.held.bytes(), long.held.weighs());
        // So are the characters of a class, which counts as one in the size, or as its
        // text does.
        let every_other: String = (0..2_000)
            .filter_map(|at| char::from_u32(0x4e00 + 2 * at))
            .collect();
        let class = pattern(&format!("[{every_other}]"));
        assert_eq!(class.size(), (2 + 3 * 2_000) / 16);
        assert!(class.first_in("b", &mut free()).unwrap().is_none());
        assert!(class.held.bytes() >= 2_000 * size_of::<(u32, u32)>());
        assert_eq!(class.held.bytes(), class.held.weighs());
        // The automaton is held beside them.
        let alone = long.held.bytes();
        long.held.due_now();
        assert!(!long.found("b", &mut free()).unwrap());
        assert_eq!(long.held.has(), (true, true));
        assert!(long.held.bytes() > alone);
        // A copy has made nothing yet, and counts with it.
        let copy = long.clone();
        assert_eq!(copy.held.has(), (false, false));
        assert!(copy.is_held_with(&long));
    }

    #[test]
    fn what_some_patterns_hold_is_bounded_together() {
        const MOST: usize = 24 << 10;
        let together = Together::up_to(MOST);
        let patterns: Vec<Pattern> = (1..=12)
            .map(|count| held_with(&together, &format!("[a-f]x{{{count}}}[0-9]y")))
            .collect();
        let text = "abcdef ax1 bxx2z ".repeat(40);
        let mut let_go = 0;
        for _ in 0..3 {
            for (pattern, count) in patterns.iter().zip(1..) {
                let there = format!("{text}c{}3y", "x".repeat(count));
                let before = patterns.iter().filter(|one| one.held.has().0).count();
                assert!(!pattern.found(&text, &mut free()).unwrap(), "{count}");
                assert!(pattern.found(&there, &mut free()).unwrap(), "{count}");
                // The one that was used keeps what it has, whatever the others hold. One
                // that had to let go makes both again.
                assert_eq!(pattern.held.has(), (true, true), "{count}");
                let with: Vec<_> = patterns.iter().filter(|one| one.held.has().0).collect();
                if with.len() <= before && before > 1 {
                    // All the others let go at once, and not one after another.
                    let_go += usize::from(with.len() == 1);
                }
                let each = patterns.iter().map(|one| one.held.weighs());
                assert_eq!(together.bytes(), each.sum::<usize>(), "after {count}");
                assert!(together.bytes() <= MOST, "{}", together.bytes());
                assert!(
                    patterns
                        .iter()
                        .all(|one| one.held.bytes() == one.held.weighs())
                );
                assert_eq!(together.listed(), with.len(), "after {count}");
            }
        }
        assert!(let_go > 2, "{let_go}");
    }

    #[test]
    fn a_pattern_that_goes_gives_back_what_it_held() {
        let together = Together::default();
        let stays = held_with(&together, "a+b");
        assert!(stays.found("aab", &mut free()).unwrap());
        let alone = together.bytes();
        assert_eq!(alone, stays.held.bytes());
        for _ in 0..1_000 {
            let copy = stays.clone();
            assert!(copy.found("aab", &mut free()).unwrap());
            assert!(together.bytes() > alone);
            drop(copy);
            assert_eq!(together.bytes(), alone);
            // Those that are gone do not pile up in the list.
            assert!(together.listed() <= 8, "{}", together.listed());
        }
    }

    /// The ranges of a class are joined, and what was room for them all is given back.
    #[test]
    fn a_class_holds_no_more_than_its_ranges() {
        let long = |of: &str| format!("(?i)[{}]", of.repeat(20_000));
        for (short, long) in [
            (r"(?i)[\w]", long(r"\w")),
            (r"(?i)[\W]", long(r"\W")),
            (r"(?i)[\w\D]", long(r"\w\D")),
        ] {
            let (short, long) = (pattern(short), pattern(&long));
            assert_eq!(long.code().bytes(), short.code().bytes());
        }
    }

    #[test]
    fn a_pattern_that_is_too_much_alone_holds_nothing() {
        let together = Together::up_to(4 << 10);
        let small = held_with(&together, "a+b");
        assert!(small.first_in("aab", &mut free()).unwrap().is_some());
        assert_eq!(small.held.has(), (true, false));
        let long = held_with(&together, "(?:ab?){900}c");
        for _ in 0..3 {
            assert!(!long.found("abab", &mut free()).unwrap());
            assert!(long.found(&("a".repeat(900) + "c"), &mut free()).unwrap());
            assert_eq!(long.held.has(), (false, false));
            assert_eq!((together.bytes(), together.listed()), (0, 0));
        }
        assert!(small.first_in("aab", &mut free()).unwrap().is_some());
        assert_eq!(together.bytes(), small.held.bytes());

        // Its instructions may have room where they and the automaton have none.
        assert!(small.found("aab", &mut free()).unwrap());
        let both = held_with(&Together::default(), "a+b");
        assert!(both.found("aab", &mut free()).unwrap());
        assert_eq!(both.held.has(), (true, true));
        let together = Together::up_to(both.held.bytes() - 1);
        let small = held_with(&together, "a+b");
        assert!(small.first_in("aab", &mut free()).unwrap().is_some());
        assert_eq!(small.held.has(), (true, false));
        assert!(small.found("aab", &mut free()).unwrap());
        // A build that checks itself makes the instructions once more, for the ways.
        assert_eq!(small.held.has(), (CHECKS, false));
        assert_eq!(small.held.bytes(), small.held.weighs());
        assert_eq!(together.bytes(), small.held.weighs());
    }

    #[test]
    fn what_a_pattern_holds_is_counted_as_it_grows() {
        // By a kind of character, by a state, and by both.
        let together = Together::default();
        let grows = held_with(&together, "[a-f]x+[0-9]y");
        for text in ["z", "y", "x", "1", "a", "ax", "axx1", "axx1y", "\u{6587}"] {
            assert_eq!(grows.found(text, &mut free()).unwrap(), text == "axx1y");
            assert_eq!(grows.held.has(), (true, true));
            assert_eq!(grows.held.bytes(), grows.held.weighs(), "after {text}");
        }
        drop(grows);
        assert_eq!(together.bytes(), 0);

        // One that gives a text up lets its automaton go, and keeps the instructions.
        let gives_up = held_with(&together, "a.{20}c");
        let short = "ab".repeat(20);
        assert!(!gives_up.found(&short, &mut free()).unwrap());
        assert_eq!(gives_up.held.has(), (true, true));
        let long = texts("ab", 1, 9_000).remove(0) + &"ab".repeat(2_000);
        assert!(!gives_up.found(&long, &mut free()).unwrap());
        assert_eq!(gives_up.held.has(), (true, false));
        assert_eq!(together.bytes(), gives_up.held.weighs());
        // And it may have another, behind a while of texts.
        if CHECKS {
            assert!(!gives_up.found(&short, &mut free()).unwrap());
            assert_eq!(gives_up.held.has(), (true, true));
        }
    }

    /// One block of a text is counted before anything is made for the use: an empty text,
    /// and a match that ends where the text begins, go through the pattern as well.
    #[test]
    fn a_use_counts_one_block_at_least() {
        let long = "(?:a{1000})?";
        let size = pattern(long).size();
        assert!(size > 1_000);
        let units = |of: &str, by: &dyn Fn(&Pattern, &mut Work)| {
            let mut work = free();
            by(&pattern(of), &mut work);
            work.units()
        };
        for (text, blocks) in [
            ("", 1),
            ("hello", 1),
            (&*"b".repeat(64), 1),
            (&*"b".repeat(65), 1),
        ] {
            let found = units(long, &|pattern, work| {
                assert!(pattern.found(text, work).unwrap());
            });
            let first = units(long, &|pattern, work| {
                assert_eq!(pattern.first_in(text, work).unwrap().unwrap().end, 0);
            });
            assert_eq!((found, first), (blocks * size, blocks * size), "{text:?}");
        }
        // Every match of one use counts the text once, and each match is an element.
        let all = units("a*", &|pattern, work| {
            assert_eq!(pattern.all_in("", false, work).unwrap().len(), 1);
        });
        assert_eq!(all, pattern("a*").size() + 1);
        // Behind the first block it counts as before.
        for (bytes, blocks) in [(1, 1), (64, 1), (65, 2), (128, 2), (129, 3)] {
            let text = "b".repeat(bytes);
            let units = units("a", &|pattern, work| {
                assert!(!pattern.found(&text, work).unwrap());
            });
            assert_eq!(units, blocks, "{bytes}");
        }
        // The empty pattern has the size 0.
        assert_eq!(
            units("", &|pattern, work| assert!(
                pattern.found("", work).unwrap()
            )),
            0
        );
    }

    #[test]
    fn a_text_that_the_automaton_gives_up_counts_as_every_other() {
        let of = "a.{20}c";
        let texts = [
            texts("ab", 1, 9_000).remove(0) + &"ab".repeat(2_000),
            texts("ab", 1, 9_000).remove(0) + "abbbbbbbbbbbbbbbbbbbbc" + &"b".repeat(500),
        ];
        for (text, is_there) in texts.iter().zip([false, true]) {
            let given_up = |pattern: &Pattern| {
                let mut automaton = Automaton::new(pattern.code()).expect("an automaton");
                automaton.found(text, |_| Ok(())).unwrap()
            };
            assert_eq!(given_up(&pattern(of)), None);
            let units = |by_ways: bool, most: Option<u64>| {
                let pattern = pattern(of);
                let mut work = Work::new(most, Limits::default());
                let found = if by_ways {
                    Looked::begun(pattern.size, &mut work)
                        .and_then(|mut looked| pattern.found_by_ways(text, &mut looked, &mut work))
                } else {
                    pattern.found(text, &mut work)
                };
                (
                    found.map_err(|failure| failure.message.clone()),
                    work.units(),
                )
            };
            let (found, all) = units(true, None);
            assert_eq!(found, Ok(is_there));
            for most in [
                None,
                Some(all),
                Some(all - 1),
                Some(all / 2),
                Some(all / 9),
                Some(1),
            ] {
                assert_eq!(units(false, most), units(true, most), "{most:?}");
            }
        }
    }

    /// The two look at a text in steps of their own: the automaton goes through a block of
    /// it at once, and steps over what no match begins in.
    #[test]
    fn a_limit_is_passed_at_the_same_count_by_both_ways() {
        let x = |count: usize| "x".repeat(count);
        let wide = |count: usize| "\u{6587}".repeat(count);
        let rows = [
            // What a match begins with stands at the end of a block.
            ("ab", x(127) + "ac" + &x(200)),
            ("ab", x(63) + "ab" + &x(200)),
            ("ab", x(300)),
            // Nothing can match from a place on, inside a block and at its end.
            ("^[ax]{3}b", x(300)),
            ("^[ax]{70}b", x(300)),
            ("^[ax]{63}b", x(300)),
            ("^[ax]{64}b", x(300)),
            // A character lies in two blocks.
            ("a\u{6587}+b", "a".to_owned() + &wide(90)),
            ("^\u{6587}{21}b", wide(90)),
            ("^\u{6587}{22}b", wide(90)),
            ("\u{6587}{30}b", x(62) + &wide(90) + "b"),
        ];
        for (of, text) in rows {
            let units = |by_ways: bool, most: u64| {
                let pattern = pattern(of);
                // The automaton is made at the first use.
                pattern.held.due_now();
                let mut work = Work::new(Some(most), Limits::default());
                let found = if by_ways {
                    Looked::begun(pattern.size, &mut work)
                        .and_then(|mut looked| pattern.found_by_ways(&text, &mut looked, &mut work))
                } else {
                    let found = pattern.found(&text, &mut work);
                    // Nothing is made where the units are not enough for one block.
                    let made = most >= pattern.size();
                    assert_eq!(pattern.held.has(), (made, made), "{of}: {most}");
                    found
                };
                (found.map_err(|failure| failure.code), work.units())
            };
            let (found, all) = units(true, u64::MAX);
            assert!(found.is_ok(), "{of}");
            for most in 0..=all {
                assert_eq!(units(false, most), units(true, most), "{of}: {most}");
            }
        }
    }

    #[test]
    fn a_pattern_may_tell_more_characters_apart_than_a_class_has_room_for() {
        // Nine classes, each of the characters whose number has one bit: 512 kinds.
        let all: Vec<char> = (0..512)
            .filter_map(|at| char::from_u32(0x4e00 + at))
            .collect();
        let class = |bit: u32| -> String {
            let held = (0..512u32).filter(|at| at >> bit & 1 == 1);
            held.map(|at| all[at as usize]).collect()
        };
        let classes: Vec<String> = (0..9).map(|bit| format!("[{}]a", class(bit))).collect();
        let kinds = pattern(&classes.join("|"));
        let mut automaton = Automaton::new(kinds.code()).expect("an automaton");
        for character in all.iter().chain(&all) {
            let is_first = *character == all[0];
            assert_eq!(
                by_both(&kinds, &mut automaton, &format!("{character}a")),
                !is_first
            );
        }
        // The same with a few states, so that none of the table is let go.
        let kinds: Vec<String> = (0..9).map(|bit| format!("[{}]", class(bit))).collect();
        let kinds = pattern(&format!("[xy](?:{})", kinds.join("|")));
        let mut automaton = Automaton::new(kinds.code()).expect("an automaton");
        for character in &all {
            assert!(!by_both(&kinds, &mut automaton, &character.to_string()));
        }
        for at in (0..60).chain(250..320).chain(0..60) {
            let text = format!("-{}x{}", all[at], all[(at + 256) % 512]);
            assert!(at == 256 || by_both(&kinds, &mut automaton, &text));
            let found = by_both(&kinds, &mut automaton, &format!("-x{}", all[at]));
            assert_eq!(found, at != 0);
        }
        assert_eq!(automaton.kept().1, 0);
        // And one that asks for more characters than a class has bits.
        let long: String = (0..200)
            .filter_map(|at| char::from_u32(0x4e00 + at))
            .collect();
        assert!(Automaton::new(pattern(&long).code()).is_none());
        for _ in 0..3 {
            assert!(found(&long, &format!("a{long}")));
            assert!(!found(&long, &long[3..]));
        }
    }
}

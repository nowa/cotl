//! The functions of command lines: `shell.words`, `shell.calls`, `shell.seen`,
//! `shell.flag`, `shell.option`, `shell.options` and `shell.quote`.
//!
//! A command line is read as a shell of POSIX reads it, and nothing is run. Two of the
//! functions read the same pieces in two ways. `shell.calls` is strict: it gives a list
//! only where every word of the text is the word that a program would get, so a rule
//! that lets something through knows all of what it lets through. `shell.seen` is
//! loose: it gives every call that it can find, inside brackets, quotes and the
//! arguments of programs that run a command, so a rule that refuses finds what is
//! written however the text is built.

mod here;
mod said;

use self::here::{Here, Lines, OF_BASH, OWN_CHARACTER};
use super::given::{Given, push};
use crate::failure::{Failure, FailureCode, Fallible, Work, in_short};
use crate::tables::HashSet;
use crate::time::Zone;
use crate::value::{List, Names, Record, Text, Value};
use std::borrow::Cow;
use std::collections::VecDeque;
use std::rc::Rc;

/// A word of a command line.
#[derive(Clone, Debug, Default)]
struct Word {
    /// What a program would get: the word with its quotes and backslashes read.
    text: String,
    /// Where it stands in the text, in bytes.
    from: usize,
    to: usize,
    /// Whether the shell computes it: it holds `$`, a backtick, a star or another mark
    /// that the shell reads, outside quotes that keep it.
    computed: bool,
    /// The texts inside it that the shell would run.
    run: Vec<Run>,
}

/// A text inside another that the shell would run: `$(…)`, `${ …; }`, or what stands
/// between backticks.
#[derive(Clone, Copy, Debug)]
struct Run {
    from: usize,
    to: usize,
    within: Within,
}

/// What stands around a text that the shell would run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Within {
    /// Round brackets. The one that closes is a part of the text, since a line with that
    /// bracket may end a here-document.
    Round,
    /// The curly brackets of `${ …; }`.
    Curly,
    Backticks {
        /// Whether they stand in double quotes, with no bracket between the two, where a
        /// shell reads a backslash before a `"` before it reads the text.
        quoted: bool,
    },
}

impl Run {
    /// The text as the shell has it that runs it. Between backticks a backslash before a
    /// backtick, a `\` or a `$` is taken away first, also in what a `'` quotes, and so
    /// backticks may stand in backticks. In double quotes one before a `"` is too.
    fn text<'a>(&self, source: &'a str) -> Cow<'a, str> {
        let text = &source[self.from..self.to];
        let Within::Backticks { quoted } = self.within else {
            return Cow::Borrowed(text);
        };
        if !text.contains('\\') {
            return Cow::Borrowed(text);
        }
        let mut read = String::with_capacity(text.len());
        let mut rest = text.chars();
        while let Some(next) = rest.next() {
            if next != '\\' {
                read.push(next);
                continue;
            }
            match rest.next() {
                Some('\n') => {}
                Some(kept @ ('`' | '\\' | '$')) => read.push(kept),
                Some('"') if quoted => read.push('"'),
                kept => {
                    read.push('\\');
                    read.extend(kept);
                }
            }
        }
        Cow::Owned(read)
    }
}

impl Word {
    /// The name of the program that it is, without the folders before it.
    fn named(&self) -> &str {
        self.text.rsplit('/').next().unwrap_or("")
    }
}

/// What joins two calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Join {
    /// `&&` and `||`: a call stands on each side.
    Both,
    /// `|`: a call stands on each side, and the second reads what the first writes.
    Pipe,
    /// `;`: a call need not follow.
    End,
    /// The end of a line: a call need not follow, and after `&&`, `||` or `|` the call
    /// goes on in the next line.
    Line,
}

/// Which stream of a call `<<` or `<<<` leads its text to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stream {
    /// The standard input, as nothing says another.
    Input,
    /// The standard input, by its number `0`.
    Numbered,
    /// Another, by its number.
    Other,
}

#[derive(Debug)]
enum Piece {
    Word(Word),
    /// A word of the shell behind which a command may begin, as `then`, where the shell
    /// reads it as its own.
    Own(Word),
    /// `&&`, `||`, `|`, `;` and the end of a line.
    Join(Join),
    /// A mark that ends a call and that plain calls do not have: `&`, `|&`, `;;`,
    /// round brackets, and the curly brackets of a group.
    Break,
    /// `>`, `<` and their kin. The word after it is where it leads, and no argument.
    Redirect,
    /// `<<<`: the word after it is the input of the call.
    Input(Stream),
    /// `<<WORD`, with its word and its number: the lines come behind the end of this one.
    Here(usize, Stream),
    /// The lines of a here-document, and where they stand in the text.
    Lines(Here, usize, usize),
    /// `#` and the rest of its line.
    Comment,
}

/// Where a text goes on behind each backslash that stands at `at` directly before the
/// end of a line. The two join the lines: a shell takes them away before it reads a
/// word or a mark, and so they are part of none.
fn past_joins(bytes: &[u8], mut at: usize) -> usize {
    while bytes.get(at) == Some(&b'\\') && bytes.get(at + 1) == Some(&b'\n') {
        at += 2;
    }
    at
}

/// The next three characters as a shell has them, also where lines are joined between
/// them: `<<`, `&&` and `$(` may stand on two lines.
struct Marks {
    /// 0 where the text is over.
    bytes: [u8; 3],
    ends: [usize; 3],
}

impl Marks {
    fn at(bytes: &[u8], mut at: usize) -> Self {
        let mut marks = Self {
            bytes: [0; 3],
            ends: [bytes.len(); 3],
        };
        for place in 0..3 {
            at = past_joins(bytes, at);
            let Some(byte) = bytes.get(at) else { break };
            at += 1;
            (marks.bytes[place], marks.ends[place]) = (*byte, at);
        }
        marks
    }

    fn are(&self, mark: &[u8]) -> bool {
        self.bytes.starts_with(mark)
    }

    /// Where the first of them, `count` in number, are over.
    fn end(&self, count: usize) -> usize {
        self.ends[count - 1]
    }

    /// Whether they open a text that the shell would run: `$(`, and `${` before a blank
    /// or a `|`, and outside double quotes `<(` and `>(` too.
    fn run(&self, quoted: bool) -> bool {
        match self.bytes {
            [b'$', b'(', _] | [b'$', b'{', b' ' | b'\t' | b'\n' | b'|'] => true,
            [b'<' | b'>', b'(', _] => !quoted,
            _ => false,
        }
    }

    /// Where the text begins that they open and that the shell would run. A bracket of
    /// arithmetic is a part of it, and the `|` of `${|` is none.
    fn inside(&self) -> usize {
        match self.bytes[2] {
            b'(' => self.end(3) - 1,
            b'|' if self.bytes[1] == b'{' => self.end(3),
            _ => self.end(2),
        }
    }
}

/// What `$'…'` says whose first quote stands at `at`, and where it is over. A
/// backslash is read in it, unlike in `'…'`: `\'` is a quote and closes nothing, and
/// `\n` the end of a line.
fn ansi_quote(source: &str, at: usize) -> (String, usize) {
    // A shell looks for the end first, and then reads what stands before it: `\c` as the
    // last is itself, and takes no quote.
    let end = closes(source.as_bytes(), at);
    let bytes = &source.as_bytes()[..end];
    let (mut said, mut at) = (Vec::new(), at + 1);
    while let Some(byte) = bytes.get(at) {
        let kept = bytes.get(at + 1).copied().filter(|_| *byte == b'\\');
        if kept.is_some()
            && let Some(after) = said::escaped(bytes, at, Some(at + 1), &mut said)
        {
            at = after;
            continue;
        }
        let (one, after) = match kept {
            None => (*byte, at + 1),
            Some(kept @ (b'\'' | b'"' | b'?')) => (kept, at + 2),
            Some(b'c') => match &bytes[at + 2..] {
                [] => {
                    said.push(b'\\');
                    (b'c', at + 2)
                }
                [byte, behind @ ..] => {
                    // `\c\\` is one character.
                    let two = *byte == b'\\' && behind.first() == Some(byte);
                    let one = if *byte == b'?' { 0x7f } else { byte & 0x1f };
                    (one, at + 3 + usize::from(two))
                }
            },
            Some(_) => (*byte, at + 1),
        };
        said.push(one);
        at = after;
    }
    // A character 0 ends the text, and the quote goes on.
    if let Some(end) = said.iter().position(|byte| *byte == 0) {
        said.truncate(end);
    }
    let said = String::from_utf8_lossy(&said).into_owned();
    (said, (end + 1).min(source.len()))
}

/// Where the backtick or the quote of `$'…'` closes that stands at `at`, or the end of
/// the text. A backslash keeps what follows it from closing, whatever else it says.
fn closes(bytes: &[u8], at: usize) -> usize {
    let mut end = at + 1;
    while end < bytes.len() && bytes[end] != bytes[at] {
        end += if bytes[end] == b'\\' { 2 } else { 1 };
    }
    end.min(bytes.len())
}

/// Which of two ways of reading is taken where the shells differ, since a text does not
/// say which one it is for: a `'` in a `${x:-…}` that stands in double quotes, `-p` behind
/// `time`, `<<` in square brackets with a blank, a here-document with a quoted WORD in which
/// bash does not find its own characters again, and a carriage return within a line.
#[derive(Clone, Copy, Debug, Default)]
struct Reading {
    /// Whether it is that of POSIX: the `'` is a character like another, and the `-p` an
    /// argument of a program `time`. In bash the `'` begins a quote, which the next one
    /// closes, and a command may begin behind the `-p`. A blank ends square brackets, and in
    /// bash it does not.
    plain: bool,
    /// Whether the text has one of them, so that the other reading may find other calls.
    met: bool,
    /// Whether each word is to be the one that the program gets. A shell takes a carriage
    /// return for a part of the word, also at the end of a line, where the writer has a
    /// system on which it is no part of the text.
    exact: bool,
}

impl Reading {
    /// Whether the carriage return at `at` stands between two words. Within a line it does so
    /// in one of the two ways to read it.
    fn is_blank(&mut self, bytes: &[u8], at: usize) -> bool {
        let ends_line = matches!(bytes.get(at + 1), None | Some(b'\n'));
        self.met |= !ends_line;
        !self.exact && (ends_line || self.plain)
    }
}

/// What is open while the end of a `$(…)` or of a `${…}` is looked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Open {
    /// Double quotes.
    Quotes,
    /// Commands, or numbers in the place of them: what is around them, what their next
    /// word is, and how much of it was read.
    Commands(Around, Next, Begun),
    /// The curly bracket of `${…}` around a name.
    Value {
        /// Whether it stands in double quotes, itself or the one around it.
        quoted: bool,
        part: Part,
    },
}

impl Open {
    /// Commands of which nothing was read.
    const fn commands(around: Around) -> Self {
        Self::Commands(around, Next::Command, Begun::Nothing)
    }
}

/// What stands around commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Around {
    /// `$(…)`, `<(…)`, `>(…)`, `(…)`, and the brackets of a list or of a pattern.
    Round,
    /// `$((…))` and `((…))`, where `<<` moves bits.
    Arithmetic,
    /// `${ …; }` and `{ …; }`.
    Curly,
    /// `case … esac`, in which a `)` closes nothing but the patterns before it.
    Case,
}

/// How much was read of a word among commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Begun {
    /// Nothing: a word may begin, and a `#` begins a comment.
    Nothing,
    /// A part, which is no word of the shell's own if something is open in it.
    Plain,
    Mixed,
}

/// What the next word among commands is. A shell reads `{`, `}`, `case` and their kin as
/// its own only where a command may begin, and as words like others behind that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    /// The first word of a command.
    Command,
    /// That, behind a `|`, where `time` is a program like others.
    Piped,
    /// That, or an option of `time`, which stands before it.
    Timed,
    /// That, or the name of a `coproc`, behind which a command may begin.
    Coproc,
    /// The name behind `function`, `for` or `select`.
    Name,
    /// A word behind the first of a command.
    Argument,
    /// What a `case` looks at.
    Subject,
    /// The `in` of a `case`.
    In,
    /// The first pattern of a `case`, or its `esac`.
    Pattern,
    /// More of the patterns, up to their `)`.
    Patterns,
    /// A word of `[[ … ]]`.
    Test,
    /// An element of `a=(…)`, or a part of a pattern in round brackets.
    Element,
}

/// Whether a word is one of the shell's own that a command may stand behind.
fn leads(word: &str) -> bool {
    matches!(
        word,
        "if" | "then"
            | "elif"
            | "else"
            | "fi"
            | "while"
            | "until"
            | "do"
            | "done"
            | "esac"
            | "{"
            | "}"
            | "!"
    )
}

impl Next {
    /// Whether a command may begin here.
    const fn begins(self) -> bool {
        matches!(
            self,
            Self::Command | Self::Piped | Self::Timed | Self::Coproc
        )
    }

    /// Whether a mark between commands, as `;` or the end of a line, is one here.
    const fn ends(self) -> bool {
        self.begins() || matches!(self, Self::Name | Self::Argument)
    }

    /// What stands behind one character of a mark between commands: the end of a line,
    /// `;`, `&` or `|`. Two of the last are no pipe.
    const fn past_mark(self, byte: u8) -> Self {
        match (byte, self) {
            _ if !self.ends() => self,
            (b'\n' | b'&', Self::Piped) => Self::Piped,
            (b'|', Self::Piped) => Self::Command,
            (b'|', _) => Self::Piped,
            _ => Self::Command,
        }
    }

    /// What stands behind a word, as it is written.
    fn behind(self, word: &str, reading: &mut Reading) -> Self {
        match self {
            Self::Timed if word.starts_with('-') => {
                reading.met = true;
                match word {
                    _ if reading.plain => Self::Argument,
                    "-p" => Self::Timed,
                    "--" => Self::Command,
                    _ => Self::Argument,
                }
            }
            Self::Command | Self::Piped | Self::Timed | Self::Coproc => match word {
                _ if leads(word) => Self::Command,
                "case" => Self::Subject,
                "time" if self != Self::Piped => Self::Timed,
                "coproc" => Self::Coproc,
                "function" | "for" | "select" => Self::Name,
                "[[" => Self::Test,
                _ if self == Self::Coproc => Self::Command,
                _ => Self::Argument,
            },
            Self::Name => Self::Command,
            Self::Subject => Self::In,
            Self::In if word == "in" => Self::Pattern,
            Self::Pattern => Self::Patterns,
            Self::Test if word == "]]" => Self::Command,
            _ => self,
        }
    }
}

/// How far a `${…}` was read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    /// Nothing of it. The first character is one of the name, whichever it is, but bash
    /// reads what stands behind the names `$?` and `$-` as a word as well.
    First,
    Name,
    /// The key of an array, in square brackets.
    Key,
    /// The word that stands in for the value, behind `-`, `=`, `+` or `?`.
    Word,
    /// Anything else, as the pattern behind `%`.
    Rest,
}

impl Part {
    /// The part in which the next character stands.
    const fn next(self, byte: u8) -> Self {
        match (self, byte) {
            (Self::First | Self::Name, b'-' | b'=' | b'+' | b'?') => Self::Word,
            (Self::First, _) | (Self::Key, b']') => Self::Name,
            (Self::Name, b'[') => Self::Key,
            (Self::Name, b':' | b'_' | b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z') => Self::Name,
            (Self::Name, _) => Self::Rest,
            (part, _) => part,
        }
    }
}

/// Where the bracket closes that was opened before `from`, or the end of the text. What
/// a shell does not read as a bracket is stepped over: brackets inside it, quotes with
/// the brackets inside them, backslashes, comments and the lines of here-documents, in
/// which a quote opens nothing. What is open is kept in a list and not in calls inside
/// one another, since a text may open as many as it has characters.
///
/// Where the bracket is that of a value, `runs` gains the texts inside it that the shell
/// would run.
fn closing<'a>(
    source: &'a str,
    from: usize,
    first: Open,
    lines: &mut Lines<'a>,
    reading: &mut Reading,
    runs: &mut Vec<Run>,
) -> usize {
    let bytes = source.as_bytes();
    // A bracket directly behind another is arithmetic, and so are those inside it, up
    // to the next `$(`.
    let opened = |at: usize, around: Around| {
        Open::commands(if Marks::at(bytes, at).are(b"((") {
            Around::Arithmetic
        } else {
            around
        })
    };
    // What is open, the last of it last.
    let mut open = vec![first];
    // The text that the shell would run which is being stepped over: how many are open
    // around it, and where it begins.
    let mut running = matches!(first, Open::Commands(..)).then_some((0, from));
    // The here-documents whose lines are still to come.
    let mut begun = VecDeque::new();
    let mut subscripts = Subscripts::default();
    // Where the word among commands begins that is being read.
    let mut word = from;
    let mut at = from;
    while at < bytes.len() {
        let joined = past_joins(bytes, at);
        if joined > at {
            at = joined;
            continue;
        }
        let byte = bytes[at];
        let marks = Marks::at(bytes, at);
        let mut closed = false;
        let Some(top) = open.last_mut() else { break };
        match top {
            Open::Commands(around, next, read) => {
                let ends_word = matches!(
                    byte,
                    b' ' | b'\t' | b'\n' | b';' | b'&' | b'|' | b'(' | b')' | b'<' | b'>'
                );
                if marks.run(true) {
                    // What it gives is a part of the word.
                    *read = Begun::Mixed;
                    running.get_or_insert((open.len(), marks.inside()));
                    at = marks.end(2) - 1;
                    open.push(if marks.bytes[1] == b'{' {
                        Open::commands(Around::Curly)
                    } else {
                        opened(at, Around::Round)
                    });
                } else if ends_word && *read != Begun::Nothing {
                    // A word that holds brackets may come here once for each of them.
                    let written = if *read == Begun::Plain {
                        source[word..at].replace("\\\n", "")
                    } else {
                        String::new()
                    };
                    let written = written.as_str();
                    // `a=(…)` and `@(…)` are one word, and the brackets are a part of it.
                    let goes_on = byte == b'('
                        && *around != Around::Arithmetic
                        && !(next.begins() && written == "!")
                        && source[word..at]
                            .trim_end_matches("\\\n")
                            .ends_with(['=', '?', '*', '+', '@', '!']);
                    if goes_on {
                        *read = Begun::Mixed;
                        open.push(Open::Commands(Around::Round, Next::Element, Begun::Nothing));
                        at += 1;
                        continue;
                    }
                    *read = Begun::Nothing;
                    let of_case = *around == Around::Case;
                    if of_case && written == "esac" && (next.begins() || *next == Next::Pattern) {
                        open.pop();
                        continue;
                    }
                    let begins = next.begins();
                    *next = next.behind(written, reading);
                    if begins && written == "case" {
                        *next = Next::Command;
                        open.push(Open::Commands(Around::Case, Next::Subject, Begun::Nothing));
                    } else if begins
                        && written == "{"
                        && matches!(around, Around::Curly | Around::Case)
                    {
                        open.push(Open::commands(Around::Curly));
                    }
                    // The mark itself is read as one that no word stands before.
                    continue;
                } else {
                    subscripts.read(bytes, at, *read == Begun::Nothing);
                    if !ends_word && !(byte == b'#' && *read == Begun::Nothing) {
                        // A curly bracket that closes is one whatever stands behind it.
                        if byte == b'}' && *read == Begun::Nothing && next.begins() {
                            closed = *around == Around::Curly;
                            *next = Next::Command;
                        } else if *read == Begun::Nothing {
                            (*read, word) = (Begun::Plain, at);
                        }
                    }
                    match byte {
                        b'\\' => at += 1,
                        b'`' => at = closes(bytes, at),
                        b'\'' => at = past_quote(source, at) - 1,
                        b'$' if marks.are(b"$'") => at = past_quote(source, at) - 1,
                        b'$' if marks.are(b"${") => {
                            *read = Begun::Mixed;
                            at = marks.end(2) - 1;
                            open.push(Open::Value {
                                quoted: false,
                                part: Part::First,
                            });
                        }
                        b'"' => {
                            *read = Begun::Mixed;
                            open.push(Open::Quotes);
                        }
                        b'#' if *read == Begun::Nothing => {
                            // The rest of the line, whose end is read as any other.
                            at = bytes[at..]
                                .iter()
                                .position(|byte| *byte == b'\n')
                                .map_or(bytes.len(), |end| at + end);
                            continue;
                        }
                        b'<' | b'>' => {
                            // The word behind it is a file, and those behind that are
                            // arguments.
                            if next.ends() {
                                *next = Next::Argument;
                            }
                            if marks.are(b"<<<") {
                                at = marks.end(3) - 1;
                            } else if marks.are(b"<<") {
                                let behind = marks.end(2);
                                let moves_bits =
                                    *around == Around::Arithmetic || subscripts.move_bits(reading);
                                let here = Here::read(source, behind, reading);
                                let here = here.filter(|_| !moves_bits);
                                if let Some((here, end)) = here {
                                    begun.push_back(here);
                                    at = end;
                                    continue;
                                }
                                at = behind - 1;
                            } else if matches!(marks.bytes[1], b'&' | b'|') {
                                at = marks.end(2) - 1;
                            }
                        }
                        b'\n' | b';' | b'&' | b'|' => {
                            *next = next.past_mark(byte);
                            // The commands behind a pattern are over: `;;`, `;&`, `;;&`.
                            let over = marks.are(b";;") || marks.are(b";&");
                            if *around == Around::Case && over {
                                *next = Next::Pattern;
                                at = marks.end(if marks.are(b";;&") { 3 } else { 2 }) - 1;
                            }
                            if byte == b'\n' && !begun.is_empty() {
                                at = lines.past(&mut begun, at + 1, true, |_, _, _| {});
                                continue;
                            }
                        }
                        // The one before the patterns of a `case`, which may be left out.
                        b'(' if *next == Next::Pattern => *next = Next::Patterns,
                        b'(' => {
                            let inside = match around {
                                _ if !next.ends() => {
                                    Open::Commands(Around::Round, Next::Element, Begun::Nothing)
                                }
                                Around::Arithmetic => Open::commands(Around::Arithmetic),
                                _ => opened(at, Around::Round),
                            };
                            open.push(inside);
                        }
                        b')' if *next == Next::Patterns => *next = Next::Command,
                        b')' => match around {
                            Around::Round | Around::Arithmetic => closed = true,
                            Around::Curly => *next = Next::Command,
                            // A `case` that has no end, which the bracket around it has.
                            Around::Case => {
                                open.pop();
                                continue;
                            }
                        },
                        _ => {}
                    }
                }
            }
            _ => {
                let (value, quoted, either) = match top {
                    Open::Value { quoted, part } => {
                        *part = part.next(byte);
                        (true, *quoted, *quoted && *part == Part::Word)
                    }
                    _ => (false, true, false),
                };
                let single = value && (byte == b'\'' || marks.are(b"$'"));
                reading.met |= single && either;
                match byte {
                    b'\\' => at += 1,
                    b'`' => {
                        let end = closes(bytes, at);
                        // bash takes the quotes in a quoted `${x:-"…"}` for none here.
                        let around = open.iter().rev().nth(1);
                        let quoted =
                            !value && !matches!(around, Some(Open::Value { quoted: true, .. }));
                        if running.is_none() {
                            runs.push(Run {
                                from: (at + 1).min(end),
                                to: end,
                                within: Within::Backticks { quoted },
                            });
                        }
                        at = end;
                    }
                    b'"' if value => open.push(Open::Quotes),
                    b'"' => closed = true,
                    b'}' if value => closed = true,
                    b'\'' | b'$' if single => {
                        if !(either && reading.plain) {
                            at = past_quote(source, at) - 1;
                        }
                    }
                    b'$' | b'<' | b'>' if marks.run(!value) => {
                        running.get_or_insert((open.len(), marks.inside()));
                        at = marks.end(2) - 1;
                        open.push(if marks.bytes[1] == b'{' {
                            Open::commands(Around::Curly)
                        } else {
                            opened(at, Around::Round)
                        });
                    }
                    b'$' if marks.are(b"${") => {
                        at = marks.end(2) - 1;
                        open.push(Open::Value {
                            quoted,
                            part: Part::First,
                        });
                    }
                    _ => {}
                }
            }
        }
        if closed {
            let last = open.pop();
            let Some(top) = open.last_mut() else {
                return at;
            };
            // Behind a group of commands another may begin. Any other bracket is a part
            // of the word that it stands in.
            if let Open::Commands(_, next, Begun::Nothing) = top
                && next.ends()
            {
                *next = Next::Command;
            }
            if let Some((_, from)) = running.filter(|(around, _)| *around == open.len()) {
                let within = match last {
                    Some(Open::Commands(Around::Curly, ..)) => Within::Curly,
                    _ => Within::Round,
                };
                runs.push(Run {
                    from,
                    to: at + usize::from(within == Within::Round),
                    within,
                });
                running = None;
            }
        }
        at += 1;
    }
    bytes.len()
}

/// Where the quote is over that begins at `at`: `'…'`, or `$'…'`, in which a backslash
/// keeps a quote from closing.
fn past_quote(source: &str, at: usize) -> usize {
    let bytes = source.as_bytes();
    if bytes[at] == b'$' {
        return ansi_quote(source, Marks::at(bytes, at).end(2) - 1).1;
    }
    bytes[at + 1..]
        .iter()
        .position(|byte| *byte == b'\'')
        .map_or(bytes.len(), |end| at + end + 2)
}

/// How many square brackets are open: what stands in those behind a name is arithmetic, as
/// in `a[1<<2]=x`, and `<<` moves bits there.
#[derive(Default)]
struct Subscripts {
    /// Those behind a name, with no blank since.
    close: usize,
    /// All of them. bash reads arithmetic past a blank too, where a variable is set and in
    /// `$[…]`. For the others the blank ends the word, and `<<` begins a here-document.
    all: usize,
}

impl Subscripts {
    /// Reads one character outside quotes. A `[` that begins a word is the program of
    /// that name.
    fn read(&mut self, bytes: &[u8], at: usize, begins: bool) {
        match bytes[at] {
            b'[' => {
                self.close += usize::from(!begins);
                self.all += 1;
            }
            b']' => {
                self.close = self.close.saturating_sub(1);
                self.all = self.all.saturating_sub(1);
            }
            b' ' | b'\t' | b'\n' => self.close = 0,
            _ => {}
        }
    }

    /// Whether `<<` moves bits here.
    const fn move_bits(&self, reading: &mut Reading) -> bool {
        if self.close > 0 || self.all == 0 {
            return self.close > 0;
        }
        reading.met = true;
        !reading.plain
    }
}

/// What stands in the text at `$(`, `${ `, `<(`, `>(` or a backtick: the text inside it,
/// which the shell would run, and where it is over. Of arithmetic, `$((…))`, the text
/// inside keeps the first bracket as well: two say what it is. `quoted` says whether it
/// stands in double quotes, with no bracket between the two.
fn inside<'a>(
    source: &'a str,
    at: usize,
    quoted: bool,
    lines: &mut Lines<'a>,
    reading: &mut Reading,
) -> (Run, usize) {
    let bytes = source.as_bytes();
    let past = |end: usize| (end + 1).min(bytes.len());
    if bytes[at] == b'`' {
        let end = closes(bytes, at);
        let run = Run {
            from: (at + 1).min(end),
            to: end,
            within: Within::Backticks { quoted },
        };
        return (run, past(end));
    }
    let marks = Marks::at(bytes, at);
    let first = match marks.bytes {
        [_, b'{', _] => Around::Curly,
        [_, _, b'('] => Around::Arithmetic,
        _ => Around::Round,
    };
    let within = match first {
        Around::Curly => Within::Curly,
        _ => Within::Round,
    };
    let first = Open::commands(first);
    let end = closing(source, marks.end(2), first, lines, reading, &mut Vec::new());
    let run = Run {
        from: marks.inside().min(end),
        to: match within {
            Within::Round => past(end),
            _ => end,
        },
        within,
    };
    (run, past(end))
}

/// Where the reading of a command line stands among its commands, as far as that says
/// which of its words are the shell's own.
struct Place {
    next: Next,
    /// How many round brackets are open in a `[[ … ]]`, where one has begun. In a shell
    /// that has none, commands stand behind its marks, and so they are read as such.
    test: Option<usize>,
}

impl Place {
    /// Reads a word as it is written, and says whether it is one of the shell's own that a
    /// command may stand behind.
    fn word(&mut self, written: &str) -> bool {
        let ends = match written {
            "]]" => self.test.take().is_some(),
            "esac" => self.next == Next::Pattern,
            _ => false,
        };
        if ends {
            self.next = Next::Command;
            return true;
        }
        let own = self.next.begins() && (leads(written) || written == "coproc");
        self.next = self.next.behind(written, &mut Reading::default());
        if self.next == Next::Test {
            (self.next, self.test) = (Next::Argument, Some(0));
        }
        own
    }

    /// Reads one character of a mark.
    fn mark(&mut self, byte: u8) {
        match (byte, &mut self.test) {
            (b'(', Some(open)) => *open += 1,
            (b')', Some(open)) if *open > 0 => *open -= 1,
            (b')' | b';', test) => *test = None,
            _ => {}
        }
        self.next = match (byte, self.next) {
            (b'(', Next::Pattern) => Next::Patterns,
            // A `;` ends all, also a `case` that is none.
            (b')' | b';', _) => Next::Command,
            (b'<' | b'>', next) if next.ends() => Next::Argument,
            (b'(', next) if next.ends() => Next::Command,
            (b'\n' | b'&' | b'|', next) => next.past_mark(byte),
            (_, next) => next,
        };
    }
}

/// Reads a command line into its pieces, and says whether a quote or a backslash at
/// its end was left open. `brackets` says that it is the text of a `$(…)`.
fn pieces<'a>(source: &'a str, brackets: bool, reading: &mut Reading) -> (Vec<Piece>, bool) {
    let bytes = source.as_bytes();
    let (mut pieces, mut open) = (Vec::new(), false);
    let mut word: Option<Word> = None;
    let mut place = Place {
        next: Next::Command,
        test: None,
    };
    let mut at = 0;
    // Ends the word that is being read, if there is one.
    let end = |word: &mut Option<Word>, at: usize, place: &mut Place, pieces: &mut Vec<Piece>| {
        if let Some(mut word) = word.take() {
            word.to = at;
            let written = source[word.from..at].replace("\\\n", "");
            pieces.push(match (place.word(&written), written.as_str()) {
                (true, "{" | "}") => Piece::Break,
                (true, _) => Piece::Own(word),
                (false, _) => Piece::Word(word),
            });
        }
    };
    // What stands in the text from `$(`, `<(`, `>(` or a backtick to where it closes:
    // it is kept as it is written, and what is inside is noted as a text that the shell
    // would run.
    fn substitution<'a>(
        source: &'a str,
        word: &mut Word,
        at: usize,
        quoted: bool,
        lines: &mut Lines<'a>,
        reading: &mut Reading,
    ) -> usize {
        let (text, after) = inside(source, at, quoted, lines, reading);
        word.computed = true;
        word.run.push(text);
        word.text.push_str(&source[at..after]);
        after
    }
    // A `$` that begins no text to run and no quote: `${…}` is kept as it is written, up
    // to where it closes. Where none closes, the `$` is a character, and what stands
    // behind it is read as if it stood outside: a shell runs nothing of such a text, and
    // the writer may have meant another end. `closed` is false from then on, so that a
    // text with many of them is not gone through once for each.
    let mut closed = true;
    let mut value =
        |word: &mut Word, at: usize, quoted: bool, lines: &mut Lines<'a>, reading: &mut Reading| {
            word.computed = true;
            let marks = Marks::at(bytes, at);
            if closed && marks.are(b"${") {
                let mut runs = Vec::new();
                let first = Open::Value {
                    quoted,
                    part: Part::First,
                };
                let end = closing(source, marks.end(2), first, lines, reading, &mut runs);
                closed = end < bytes.len();
                if closed {
                    word.run.append(&mut runs);
                    word.text.push_str(&source[at..=end]);
                    return end + 1;
                }
            }
            word.text.push('$');
            at + 1
        };
    let mut lines = Lines::of(source);
    // The here-documents whose lines are still to come, and what says that `<<` begins
    // none: how many brackets of arithmetic are open, and those behind a name.
    let (mut begun, mut heres): (VecDeque<Here>, usize) = (VecDeque::new(), 0);
    let (mut arithmetic, mut subscripts) = (0_usize, Subscripts::default());
    while at < bytes.len() {
        // Between two words lines that are joined are no word, and in one no part of it.
        let joined = past_joins(bytes, at);
        if joined > at {
            at = joined;
            continue;
        }
        let character = source[at..].chars().next().unwrap_or(' ');
        subscripts.read(bytes, at, word.is_none());
        match character {
            ' ' | '\t' | '\r' if character != '\r' || reading.is_blank(bytes, at) => {
                end(&mut word, at, &mut place, &mut pieces);
                at += 1;
            }
            '\n' => {
                end(&mut word, at, &mut place, &mut pieces);
                place.mark(b'\n');
                pieces.push(Piece::Join(Join::Line));
                at = lines.past(&mut begun, at + 1, brackets, |here, from, to| {
                    pieces.push(Piece::Lines(here, from, to));
                });
            }
            '#' if word.is_none() => {
                at = bytes[at..]
                    .iter()
                    .position(|byte| *byte == b'\n')
                    .map_or(bytes.len(), |line_end| at + line_end);
                pieces.push(Piece::Comment);
            }
            '&' | '|' | ';' | '(' | ')' => {
                end(&mut word, at, &mut place, &mut pieces);
                let marks = Marks::at(bytes, at);
                match character {
                    '(' if arithmetic > 0 || marks.are(b"((") => arithmetic += 1,
                    ')' => arithmetic = arithmetic.saturating_sub(1),
                    _ => {}
                }
                let (piece, width) = match marks.bytes {
                    [b'&', b'&', _] | [b'|', b'|', _] => (Piece::Join(Join::Both), 2),
                    [b'&', b'>', b'>'] => (Piece::Redirect, 3),
                    [b'&', b'>', _] => (Piece::Redirect, 2),
                    [b'|', b'&', _] | [b';', b';', _] => (Piece::Break, 2),
                    [b'|', ..] => (Piece::Join(Join::Pipe), 1),
                    [b';', ..] => (Piece::Join(Join::End), 1),
                    _ => (Piece::Break, 1),
                };
                for byte in &marks.bytes[..width] {
                    place.mark(*byte);
                }
                pieces.push(piece);
                at = marks.end(width);
            }
            '<' | '>' if Marks::at(bytes, at).bytes[1] == b'(' => {
                // `<(…)` and `>(…)` run what is inside them, and stand in their word
                // as the name of a file.
                let word = word.get_or_insert_with(|| Word {
                    from: at,
                    ..Word::default()
                });
                at = substitution(source, word, at, false, &mut lines, reading);
            }
            '<' | '>' => {
                // Digits that stand directly before it say which stream it leads, and
                // are no word, up to the highest number that a stream may have.
                let before = word.as_ref().filter(|word| !word.computed);
                let number =
                    before.map_or(Cow::Borrowed(""), |word| unjoined(&source[word.from..at]));
                let is_number = before.is_some()
                    && number.bytes().all(|byte| byte.is_ascii_digit())
                    && number.parse::<i32>().is_ok();
                let stream = match (is_number, number.trim_start_matches('0')) {
                    (false, _) => Stream::Input,
                    (true, "") => Stream::Numbered,
                    (true, _) => Stream::Other,
                };
                if is_number {
                    word = None;
                } else {
                    end(&mut word, at, &mut place, &mut pieces);
                }
                place.mark(bytes[at]);
                let marks = Marks::at(bytes, at);
                if marks.are(b"<<<") {
                    pieces.push(Piece::Input(stream));
                    at = marks.end(3);
                    continue;
                }
                if marks.are(b"<<")
                    && arithmetic == 0
                    && !subscripts.move_bits(reading)
                    && let Some((mut here, behind)) = Here::read(source, marks.end(2), reading)
                {
                    here.number = heres;
                    begun.push_back(here);
                    pieces.push(Piece::Here(heres, stream));
                    heres += 1;
                    at = behind;
                    continue;
                }
                let mut width = 1;
                if matches!(marks.bytes[width], b'<' | b'>' | b'&' | b'|') {
                    width += 1;
                }
                if matches!(marks.bytes[width], b'<' | b'-') {
                    width += 1;
                }
                at = marks.end(width);
                pieces.push(Piece::Redirect);
            }
            _ => {
                let word = word.get_or_insert_with(|| Word {
                    from: at,
                    ..Word::default()
                });
                match character {
                    '\\' => match source[at + 1..].chars().next() {
                        Some(kept) => {
                            word.text.push(kept);
                            at += 1 + kept.len_utf8();
                        }
                        None => {
                            open = true;
                            at += 1;
                        }
                    },
                    '\'' => {
                        let close = bytes[at + 1..].iter().position(|byte| *byte == b'\'');
                        let to = close.map_or(bytes.len(), |close| at + 1 + close);
                        word.text.push_str(&source[at + 1..to]);
                        open |= close.is_none();
                        at = (to + 1).min(bytes.len());
                    }
                    '"' => {
                        at += 1;
                        loop {
                            let Some(inside) = source[at..].chars().next() else {
                                open = true;
                                break;
                            };
                            match inside {
                                '"' => {
                                    at += 1;
                                    break;
                                }
                                // Inside double quotes a backslash keeps only these.
                                '\\' if matches!(
                                    bytes.get(at + 1),
                                    Some(b'"' | b'\\' | b'$' | b'`')
                                ) =>
                                {
                                    word.text.push(char::from(bytes[at + 1]));
                                    at += 2;
                                }
                                '\\' if bytes.get(at + 1) == Some(&b'\n') => at += 2,
                                '`' => {
                                    at = substitution(source, word, at, true, &mut lines, reading)
                                }
                                '$' if Marks::at(bytes, at).run(true) => {
                                    at = substitution(source, word, at, true, &mut lines, reading)
                                }
                                '$' => at = value(word, at, true, &mut lines, reading),
                                inside => {
                                    word.text.push(inside);
                                    at += inside.len_utf8();
                                }
                            }
                        }
                    }
                    '`' => at = substitution(source, word, at, false, &mut lines, reading),
                    '$' if Marks::at(bytes, at).run(false) => {
                        at = substitution(source, word, at, false, &mut lines, reading)
                    }
                    // `$'…'` and `$"…"` are quotes, and their `$` is no part of the
                    // word. A shell that does not know them has another word there.
                    '$' if Marks::at(bytes, at).are(b"$'") => {
                        let (said, end) = ansi_quote(source, Marks::at(bytes, at).end(2) - 1);
                        word.computed = true;
                        word.text.push_str(&said);
                        at = end;
                    }
                    '$' if Marks::at(bytes, at).are(b"$\"") => {
                        word.computed = true;
                        at += 1;
                    }
                    '$' => at = value(word, at, false, &mut lines, reading),
                    '*' | '?' | '[' | '{' | '}' => {
                        word.computed = true;
                        word.text.push(character);
                        at += 1;
                    }
                    '~' | '!' if at == word.from => {
                        word.computed = true;
                        word.text.push(character);
                        at += 1;
                    }
                    // A shell also reads `~` as a home after `=` and `:`: some in every
                    // word, some where a variable is set, as in `export PATH=~/bin`.
                    '~' if matches!(bytes[at - 1], b'=' | b':') => {
                        word.computed = true;
                        word.text.push(character);
                        at += 1;
                    }
                    other => {
                        word.text.push(other);
                        at += other.len_utf8();
                    }
                }
            }
        }
    }
    end(&mut word, at.min(bytes.len()), &mut place, &mut pieces);
    (pieces, open)
}

/// A part of a text as it is written, but for the ends of lines that a backslash joins.
fn unjoined(written: &str) -> Cow<'_, str> {
    if written.contains("\\\n") {
        Cow::Owned(written.replace("\\\n", ""))
    } else {
        Cow::Borrowed(written)
    }
}

/// The lines of the here-documents of a text, each as `read` has them, by their numbers.
/// One whose end is missing may have none.
fn heres<T>(pieces: &[Piece], mut read: impl FnMut(&Here, usize, usize) -> T) -> Vec<Option<T>> {
    let mut all = Vec::new();
    for piece in pieces {
        if let Piece::Lines(here, from, to) = piece {
            all.resize_with(all.len().max(here.number + 1), || None);
            all[here.number] = Some(read(here, *from, *to));
        }
    }
    all
}

/// Whether a word, as it is written, gives a variable a value: `NAME=…`.
fn assigns(source: &str, word: &Word) -> bool {
    let written = unjoined(&source[word.from..word.to]);
    let written = written.as_bytes();
    let name = written
        .iter()
        .take_while(|byte| byte.is_ascii_alphanumeric() || **byte == b'_')
        .count();
    let after = &written[name..];
    name > 0
        && !written[0].is_ascii_digit()
        && (after.starts_with(b"=") || after.starts_with(b"+="))
}

/// The words of the shell that begin a part of a call and are not its program.
const BEFORE_A_CALL: [&str; 9] = [
    "if", "then", "elif", "else", "while", "until", "do", "!", "coproc",
];

/// The words of the shell that stand where a program would and run nothing by
/// themselves.
const NO_PROGRAM: [&str; 8] = [
    "for", "case", "select", "function", "fi", "done", "esac", "in",
];

/// A call that was found: its words, the text that it is, and the input that is written
/// for it.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Call {
    words: Vec<String>,
    text: String,
    input: Option<Text>,
}

impl Call {
    fn of(source: &str, words: &[Word], input: Option<Text>) -> Self {
        let (from, to) = (
            words.first().map_or(0, |word| word.from),
            words.last().map_or(0, |word| word.to),
        );
        Self {
            words: words.iter().map(|word| word.text.clone()).collect(),
            text: source[from..to].to_owned(),
            input,
        }
    }

    /// The names of the record of a call, which all calls of one use hold together.
    fn names() -> Rc<Names> {
        Names::of(["program", "words", "text", "input"].map(Text::from))
    }

    /// The call as a record: `{program, words, text, input}`.
    fn value(self, names: &Rc<Names>, work: &mut Work) -> Fallible<Value> {
        work.make_list(self.words.len())?;
        work.through_text(self.text.len())?;
        let words: Vec<Value> = self.words.into_iter().map(Value::text).collect();
        let values = vec![
            words.first().map_or_else(|| Value::text(""), Value::clone),
            Value::list(words),
            Value::text(self.text),
            self.input.map_or(Value::None, Value::Text),
        ];
        Ok(Value::Record(Record::of_names(names.clone(), values)))
    }
}

/// Whether the program of a call is the shell's own `exec`. With an input and no program
/// behind it, it gives that input to every call that follows.
fn is_exec(words: &[Word]) -> bool {
    let mut words = words.iter().map(|word| word.text.as_str());
    words.find(|word| !word.starts_with('-') && !matches!(*word, "command" | "builtin"))
        == Some("exec")
}

/// Why a `<<<` with nothing behind it is no plain call.
const NO_WORD: &str = "a word is missing behind `<<<`";

/// The plain calls of a command line, or why it is more than plain calls.
fn plain_calls(source: &str) -> Result<Vec<Call>, String> {
    if source.contains('\0') {
        return Err("it holds a character 0".to_owned());
    }
    let mut reading = Reading {
        exact: true,
        ..Reading::default()
    };
    let (pieces, open) = pieces(source, false, &mut reading);
    if open {
        return Err("a quote is left open".to_owned());
    }
    let mut lines = heres(&pieces, |here, from, to| here.plain(&source[from..to]));
    let (mut calls, mut words) = (Vec::new(), Vec::<Word>::new());
    let mut needs_call = false;
    // The input that the call has, whether the next word is one, and whether the call
    // stands behind a `|`.
    let (mut input, mut is_input, mut piped) = (None::<String>, false, false);
    let close = |words: &mut Vec<Word>, input: &mut Option<String>, calls: &mut Vec<Call>| {
        let input = input.take();
        if words.is_empty() && input.is_some() {
            return Err("an input stands beside no call".to_owned());
        }
        if input.is_some() && is_exec(words) {
            return Err("`exec` gives its input to the calls behind it".to_owned());
        }
        if let Some(first) = words.first() {
            // `time` is a word of the shell as well: `shell.seen` reads it as a program
            // that runs a command, which it also is.
            if BEFORE_A_CALL.contains(&first.text.as_str())
                || NO_PROGRAM.contains(&first.text.as_str())
                || first.text == "time"
            {
                return Err(format!(
                    "`{}` is a word of the shell, and no program",
                    first.text
                ));
            }
            calls.push(Call::of(source, words, input.map(Text::new)));
            words.clear();
        }
        Ok(())
    };
    for piece in pieces {
        match piece {
            Piece::Word(word) if word.computed => {
                return Err(format!(
                    "the shell computes the word `{}`",
                    in_short(&source[word.from..word.to])
                ));
            }
            Piece::Word(word) if is_input => {
                if word.text.contains(OF_BASH) {
                    return Err(OWN_CHARACTER.to_owned());
                }
                input = Some(word.text + "\n");
                is_input = false;
            }
            Piece::Word(word) if words.is_empty() && assigns(source, &word) => {
                return Err(format!(
                    "`{}` sets a variable for the call",
                    in_short(&source[word.from..word.to])
                ));
            }
            Piece::Word(word) => {
                words.push(word);
                needs_call = false;
            }
            Piece::Own(word) => {
                return Err(format!(
                    "`{}` is a word of the shell, and no program",
                    word.text
                ));
            }
            Piece::Join(_) if is_input => return Err(NO_WORD.to_owned()),
            Piece::Join(Join::Line) if words.is_empty() && input.is_none() => {}
            Piece::Join(join) => {
                let both = matches!(join, Join::Both | Join::Pipe);
                if words.is_empty() && (both || needs_call) {
                    return Err("a call is missing beside `&&`, `||` or `|`".to_owned());
                }
                close(&mut words, &mut input, &mut calls)?;
                (needs_call, piped) = (both, join == Join::Pipe);
            }
            Piece::Break => {
                return Err(
                    "it holds `&`, a bracket or another mark that plain calls do not have"
                        .to_owned(),
                );
            }
            Piece::Redirect => return Err("it leads a stream to or from a file".to_owned()),
            Piece::Input(stream) | Piece::Here(_, stream) if stream != Stream::Input => {
                return Err("a number stands before `<<`".to_owned());
            }
            // Of several inputs bash takes the last, and zsh gives the call each of them.
            Piece::Input(_) | Piece::Here(..) if input.is_some() || is_input => {
                return Err("a call has several inputs".to_owned());
            }
            Piece::Input(_) | Piece::Here(..) if piped => {
                return Err("a call behind `|` has an input of its own".to_owned());
            }
            Piece::Input(_) => is_input = true,
            Piece::Here(number, _) => {
                let text = lines.get_mut(number).and_then(Option::take);
                let missing = Err("the line that ends a here-document is missing");
                input = Some(text.unwrap_or(missing)?);
            }
            Piece::Lines(..) => {}
            Piece::Comment => return Err("it holds a comment".to_owned()),
        }
    }
    if is_input {
        return Err(NO_WORD.to_owned());
    }
    if needs_call && words.is_empty() {
        return Err("a call is missing after `&&`, `||` or `|`".to_owned());
    }
    close(&mut words, &mut input, &mut calls)?;
    if calls.is_empty() {
        return Err("it holds no call".to_owned());
    }
    Ok(calls)
}

/// How deep texts that run inside one another are looked into. What stands deeper fails
/// the function: a rule that refuses must not take it for a text without a call.
const DEEPEST: u32 = 8;

/// How many programs that run a command may stand before one, as in `sudo env nice ls`.
/// They are words of one text, and each is a call of its own with all words behind it.
const MOST_BEFORE: u32 = 16;

/// The shells that run a text given after `-c`.
const SHELLS: [&str; 7] = ["sh", "bash", "zsh", "dash", "ksh", "fish", "ash"];

/// A program that runs the command that stands after its own options.
struct Runner {
    name: &'static str,
    /// Its options of one letter that take a value.
    short: &'static str,
    /// Its options of a word that take a value, which may stand in the next word.
    long: &'static [&'static str],
    /// How many words stand between its options and the command.
    before: usize,
}

const fn runner(
    name: &'static str,
    short: &'static str,
    long: &'static [&'static str],
    before: usize,
) -> Runner {
    Runner {
        name,
        short,
        long,
        before,
    }
}

const RUNNERS: [Runner; 15] = [
    runner(
        "sudo",
        "CDghpRrTtUu",
        &[
            "chdir",
            "chroot",
            "close-from",
            "command-timeout",
            "group",
            "host",
            "other-user",
            "prompt",
            "role",
            "type",
            "user",
        ],
        0,
    ),
    runner("doas", "Cu", &[], 0),
    runner(
        "env",
        "aCSu",
        &["argv0", "chdir", "split-string", "unset"],
        0,
    ),
    runner("nohup", "", &[], 0),
    runner("nice", "n", &["adjustment"], 0),
    runner(
        "ionice",
        "cnPpu",
        &["class", "classdata", "pgid", "pid", "uid"],
        0,
    ),
    runner("time", "fo", &["format", "output"], 0),
    runner("command", "", &[], 0),
    runner("exec", "a", &[], 0),
    runner("builtin", "", &[], 0),
    runner(
        "xargs",
        "adEILnPs",
        &[
            "arg-file",
            "delimiter",
            "max-args",
            "max-chars",
            "max-procs",
            "process-slot-var",
        ],
        0,
    ),
    runner("stdbuf", "eio", &["error", "input", "output"], 0),
    runner("setsid", "", &[], 0),
    // A length of time stands before the command.
    runner("timeout", "ks", &["kill-after", "signal"], 1),
    runner("watch", "nqs", &["equexit", "interval", "shotsdir"], 0),
];

/// `ssh`: after its options the host stands, and then a command line of the host.
const SSH: Runner = runner("ssh", "BbcDEeFIiJLlmOopQRSWw", &[], 1);

/// `trap`: after its options a command line stands, and then when it is run.
const TRAP: Runner = runner("trap", "", &[], 0);

/// An option that a program was given.
struct Opt<'a> {
    /// Its letter, or its word with the two dashes.
    name: &'a str,
    /// Its value, where it takes one.
    value: Option<&'a str>,
    /// How many of the words stand up to its end.
    upto: usize,
}

/// What stands at the head of the words of a program: its options, read as `getopt`
/// reads them.
struct Head<'a> {
    given: Vec<Opt<'a>>,
    /// The words after the options.
    rest: &'a [Word],
}

impl<'a> Head<'a> {
    /// Reads the options. A letter that takes a value takes the rest of its word, or
    /// the next word: `-uroot`, `-u root`. A word takes what stands after its `=`, or
    /// the next word where it is one that takes a value: `--user=root`, `--user root`.
    /// `--` ends the options.
    fn of(words: &'a [Word], runner: &Runner) -> Self {
        let mut given = Vec::new();
        let mut at = 0;
        while let Some(word) = words.get(at) {
            let text = word.text.as_str();
            if text == "--" {
                at += 1;
                break;
            }
            if !text.starts_with('-') || text == "-" {
                break;
            }
            at += 1;
            // The option, with its value where that stands in the next word.
            let mut give = |name: &'a str, value: Option<&'a str>, takes_next: bool| {
                let value = value.or_else(|| {
                    let next = words.get(at).filter(|_| takes_next);
                    next.map(|word| word.text.as_str())
                });
                at += usize::from(takes_next);
                given.push(Opt {
                    name,
                    value,
                    upto: at,
                });
            };
            if let Some(long) = text.strip_prefix("--") {
                match long.split_once('=') {
                    Some((name, value)) => give(&text[..2 + name.len()], Some(value), false),
                    // A word that is cut short is the option still.
                    None => give(
                        text,
                        None,
                        runner.long.iter().any(|known| known.starts_with(long)),
                    ),
                }
                continue;
            }
            // Letters one after another, up to the first that takes a value.
            for (from, letter) in text.char_indices().skip(1) {
                let to = from + letter.len_utf8();
                if runner.short.contains(letter) {
                    let after = Some(&text[to..]).filter(|after| !after.is_empty());
                    give(&text[from..to], after, after.is_none());
                    break;
                }
                give(&text[from..to], None, false);
            }
        }
        Self {
            given,
            rest: words.get(at..).unwrap_or(&[]),
        }
    }

    /// An option that was given, by its letter or by its word. The word may be cut
    /// short, as `getopt` lets it be.
    fn option(&self, letter: &str, word: &str) -> Option<&Opt<'a>> {
        self.given
            .iter()
            .find(|given| match given.name.strip_prefix("--") {
                Some(long) => !long.is_empty() && word.starts_with(long),
                None => given.name == letter,
            })
    }
}

/// What `shell.seen` has found so far.
struct Seen<'w> {
    calls: Vec<Call>,
    /// How many words the calls have. All of them are held to the length of one list,
    /// since each program before a command is a call with all the words behind it.
    words: usize,
    /// The inputs of calls that the text writes, with how deep each stands.
    inputs: Vec<(Input, u32)>,
    /// Whether a call may run its input as a command line.
    runs_input: bool,
    /// The calls found so far, once the inputs are read: one that an input has again is
    /// not given again.
    found: Option<HashSet<Call>>,
    reading: Reading,
    work: &'w mut Work,
}

/// What a call may get as its input.
enum Input {
    /// The lines of a here-document, or the word behind `<<<`.
    Text(Text),
    /// What `echo` writes, with the words behind its name.
    Echo(Vec<Word>),
    /// What `printf` writes.
    Printf(Vec<Word>),
}

impl Default for Input {
    fn default() -> Self {
        Self::Text(Text::default())
    }
}

impl Input {
    /// The texts of which one is the input.
    fn texts(self, work: &mut Work) -> Fallible<Vec<String>> {
        match self {
            Self::Text(text) => Ok(vec![text.as_str().to_owned()]),
            Self::Echo(words) => Ok(said::echo(&words)),
            Self::Printf(words) => said::printf(&words, work),
        }
    }
}

/// Fails where a text stands too deep to be looked into.
fn looked_into(depth: u32) -> Fallible<()> {
    if depth <= DEEPEST {
        return Ok(());
    }
    let message = format!("the text runs texts inside one another over {DEEPEST} deep");
    Err(Failure::by_language(FailureCode::Limit, message))
}

/// Every call that is written in a text, which is that of a `$(…)` where `brackets`
/// says so.
fn seen_calls(source: &str, brackets: bool, depth: u32, seen: &mut Seen<'_>) -> Fallible<()> {
    seen.work.through_text(source.len())?;
    looked_into(depth)?;
    let (pieces, _) = pieces(source, brackets, &mut seen.reading);
    let lines = heres(&pieces, |here, from, to| {
        Text::new(here.lines(&source[from..to]))
    });
    let mut words: Vec<Word> = Vec::new();
    // What is written for the input of the call.
    let mut input: Option<String> = None;
    // Whether the next word is where a stream leads, and of which stream it is the text.
    let mut target: Option<Option<Stream>> = None;
    for piece in pieces {
        match piece {
            Piece::Word(word) => {
                if let Some(is_input) = target.take() {
                    // Where a stream leads is no argument, and may still run a text.
                    seen_inside(source, &word, depth, seen)?;
                    if let Some(stream) = is_input {
                        seen.work.through_text(word.text.len())?;
                        if stream != Stream::Other {
                            let input = input.get_or_insert_default();
                            input.push_str(&word.text);
                            input.push('\n');
                        }
                        seen.inputs.push((Input::Text(Text::new(word.text)), depth));
                    }
                } else {
                    words.push(word);
                }
            }
            Piece::Join(_) | Piece::Break | Piece::Own(_) => {
                target = None;
                let (words, input) = (std::mem::take(&mut words), input.take());
                seen_call(source, &words, input.map(Text::new), depth, seen)?;
            }
            Piece::Redirect => target = Some(None),
            Piece::Input(stream) => target = Some(Some(stream)),
            Piece::Comment => {}
            Piece::Here(number, stream) => {
                // One whose end is missing may have no lines.
                if stream != Stream::Other
                    && let Some(Some(lines)) = lines.get(number)
                {
                    input.get_or_insert_default().push_str(lines.as_str());
                }
            }
            Piece::Lines(here, ..) => {
                let Some(Some(lines)) = lines.get(here.number) else {
                    continue;
                };
                seen.work.through_text(lines.as_str().len())?;
                if !here.quoted {
                    for run in here::run_among(lines.as_str(), &mut seen.reading) {
                        seen_run(lines.as_str(), run, depth, seen)?;
                    }
                }
                seen.inputs.push((Input::Text(lines.clone()), depth));
            }
        }
    }
    seen_call(source, &words, input.map(Text::new), depth, seen)
}

/// The calls of a text inside another that the shell would run.
fn seen_run(source: &str, run: Run, depth: u32, seen: &mut Seen<'_>) -> Fallible<()> {
    let brackets = run.within == Within::Round;
    seen_calls(&run.text(source), brackets, depth + 1, seen)
}

/// The calls in the texts that a word would run.
fn seen_inside(source: &str, word: &Word, depth: u32, seen: &mut Seen<'_>) -> Fallible<()> {
    for run in &word.run {
        seen_run(source, *run, depth, seen)?;
    }
    Ok(())
}

/// One call of a text, and the calls that it holds.
fn seen_call(
    source: &str,
    words: &[Word],
    input: Option<Text>,
    depth: u32,
    seen: &mut Seen<'_>,
) -> Fallible<()> {
    for word in words {
        seen_inside(source, word, depth, seen)?;
    }
    seen_program(source, words, input.as_ref(), depth, 0, seen)
}

/// The call of a program, and what the program runs. What its words hold was looked into.
/// `before` is how many programs of the same command stand before it. Each of them has the
/// input that is written for the first.
fn seen_program(
    source: &str,
    words: &[Word],
    input: Option<&Text>,
    depth: u32,
    before: u32,
    seen: &mut Seen<'_>,
) -> Fallible<()> {
    // What stands before the program: variables that are set, and words of the shell.
    let set = words
        .iter()
        .take_while(|word| assigns(source, word) || BEFORE_A_CALL.contains(&word.text.as_str()))
        .count();
    let words = &words[set..];
    let Some(first) = words.first() else {
        return Ok(());
    };
    if NO_PROGRAM.contains(&first.text.as_str()) {
        return Ok(());
    }
    if before > MOST_BEFORE {
        let message = format!("over {MOST_BEFORE} programs that run a command stand before one");
        return Err(Failure::by_language(FailureCode::Limit, message));
    }
    seen.words += words.len();
    seen.work.list_fits(seen.words)?;
    seen.work.count(1)?;
    let call = Call::of(source, words, input.cloned());
    let is_new = match &mut seen.found {
        Some(found) => found.insert(call.clone()),
        None => true,
    };
    if is_new {
        seen.calls.push(call);
    }
    // A program that runs a command: the command is a call as well.
    let program = first.named();
    let rest = &words[1..];
    // A shell may be the word of a program that is not known to run one, as in
    // `docker exec -i web sh`.
    seen.runs_input |= matches!(program, "eval" | "ssh" | "source" | ".")
        || words.iter().any(|word| SHELLS.contains(&word.named()));
    if SHELLS.contains(&program) {
        // The text after `-c`, which may stand among other letters, as in `-lc`.
        let option = rest.iter().position(|word| {
            word.text.starts_with('-') && !word.text.starts_with("--") && word.text.contains('c')
        });
        if let Some(text) = option.and_then(|at| rest.get(at + 1)) {
            seen_calls(&text.text, false, depth + 1, seen)?;
        }
        return Ok(());
    }
    match program {
        "eval" => seen_calls(&said::joined(rest), false, depth + 1, seen)?,
        "ssh" => {
            // After the options and the host, the words are a command line of the host.
            let command = Head::of(rest, &SSH).rest;
            let command = command.get(SSH.before..).unwrap_or(&[]);
            seen_calls(&said::joined(command), false, depth + 1, seen)?;
        }
        "trap" => {
            // With an option it lists what is set. Before the name of a signal, `-` stands
            // for what the shell does by itself.
            let head = Head::of(rest, &TRAP);
            if let ([command, _, ..], []) = (head.rest, head.given.as_slice())
                && command.text != "-"
            {
                seen_calls(&command.text, false, depth + 1, seen)?;
            }
        }
        // What they write may be the input of a shell.
        "echo" => seen.inputs.push((Input::Echo(rest.to_vec()), depth)),
        "printf" => seen.inputs.push((Input::Printf(rest.to_vec()), depth)),
        "find" => {
            // What stands after `-exec` and its kin, up to `;` or `+`, is a command.
            let mut at = 0;
            while at < rest.len() {
                at += 1;
                let runs = matches!(
                    rest[at - 1].text.as_str(),
                    "-exec" | "-execdir" | "-ok" | "-okdir"
                );
                if runs {
                    let command = &rest[at..];
                    let length = command
                        .iter()
                        .position(|word| matches!(word.text.as_str(), ";" | "+"))
                        .unwrap_or(command.len());
                    seen_program(source, &command[..length], input, depth, before + 1, seen)?;
                    at += length;
                }
            }
        }
        _ => {
            if let Some(runner) = RUNNERS.iter().find(|runner| runner.name == program) {
                seen_command(source, runner, rest, input, depth, before + 1, seen)?;
            }
        }
    }
    Ok(())
}

/// The command that a program runs after its own options, and the calls that it holds.
/// The words are those after the name of the program.
fn seen_command(
    source: &str,
    runner: &Runner,
    words: &[Word],
    input: Option<&Text>,
    depth: u32,
    before: u32,
    seen: &mut Seen<'_>,
) -> Fallible<()> {
    let head = Head::of(words, runner);
    let mut command = head.rest;
    if runner.name == "env" {
        let split = head.option("S", "split-string");
        if let Some((split, upto)) = split.and_then(|split| Some((split.value?, split.upto))) {
            // What `-S` holds is options and words of `env` once more, and the words
            // after it follow them.
            let mut text = split.to_owned();
            for word in words.get(upto..).unwrap_or(&[]) {
                text.push(' ');
                text.push_str(&word.text);
            }
            seen.work.through_text(text.len())?;
            looked_into(depth + 1)?;
            let words: Vec<Word> = (pieces(&text, false, &mut seen.reading).0.into_iter())
                .filter_map(|piece| match piece {
                    Piece::Word(word) | Piece::Own(word) => Some(word),
                    _ => None,
                })
                .collect();
            for word in &words {
                seen_inside(&text, word, depth + 1, seen)?;
            }
            return seen_command(&text, runner, &words, input, depth + 1, before, seen);
        }
        // A dash alone, which is `-i`, and variables that are set for the command stand
        // before it.
        let set = command
            .iter()
            .take_while(|word| word.text == "-" || assigns(source, word))
            .count();
        command = &command[set..];
    }
    let command = command.get(runner.before..).unwrap_or(&[]);
    if runner.name == "watch" && head.option("x", "exec").is_none() {
        // Without `-x`, `watch` hands its words to a shell as one text.
        return seen_calls(&said::joined(command), false, depth + 1, seen);
    }
    seen_program(source, command, input, depth, before, seen)
}

/// `shell.words`: one call as its words, with the quotes and the backslashes read.
/// Nothing else is read: `&&` and `>` are words here.
pub(super) fn words(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let text = given.text(0)?;
    work.through_text(text.len())?;
    let source = text.as_str();
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut characters = source.chars().peekable();
    let open = || given.fail(FailureCode::BadInput, "a quote is left open");
    while let Some(character) = characters.next() {
        match character {
            ' ' | '\t' | '\n' | '\r' => {
                if let Some(word) = word.take() {
                    push(&mut words, Value::text(word), work)?;
                }
            }
            '\\' => match characters.next() {
                Some('\n') => {}
                Some(kept) => word.get_or_insert_default().push(kept),
                None => return Err(open()),
            },
            '\'' => {
                let word = word.get_or_insert_default();
                loop {
                    match characters.next() {
                        Some('\'') => break,
                        Some(inside) => word.push(inside),
                        None => return Err(open()),
                    }
                }
            }
            '"' => {
                let word = word.get_or_insert_default();
                loop {
                    match characters.next() {
                        Some('"') => break,
                        Some('\\') => match characters.peek() {
                            Some('"' | '\\' | '$' | '`') => word.extend(characters.next()),
                            Some('\n') => {
                                characters.next();
                            }
                            _ => word.push('\\'),
                        },
                        Some(inside) => word.push(inside),
                        None => return Err(open()),
                    }
                }
            }
            other => word.get_or_insert_default().push(other),
        }
    }
    if let Some(word) = word {
        push(&mut words, Value::text(word), work)?;
    }
    Ok(Value::list(words))
}

/// `shell.calls`: a command line as a list of `{program, words, text, input}`, where it is
/// plain calls joined by `&&`, `||`, `;` and `|`.
pub(super) fn calls(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let text = given.text(0)?;
    work.through_text(text.len())?;
    let calls = plain_calls(text.as_str()).map_err(|why| {
        given.fail(
            FailureCode::BadInput,
            &format!("the text is more than plain calls: {why}"),
        )
    })?;
    let (names, mut list) = (Call::names(), Vec::with_capacity(calls.len()));
    for call in calls {
        let call = call.value(&names, work)?;
        push(&mut list, call, work)?;
    }
    Ok(Value::list(list))
}

/// `shell.seen`: every call whose words are written in the text. Where the shells read it
/// in two ways, those that the second finds and the first did not come last.
pub(super) fn seen(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let text = given.text(0)?;
    let (mut calls, reading) = seen_as(text.as_str(), false, work)?;
    if reading.met {
        #[expect(
            clippy::mutable_key_type,
            reason = "what changes in a `Text` is its hash, once it is worked out"
        )]
        let found: HashSet<Call> = calls.iter().cloned().collect();
        let (more, _) = seen_as(text.as_str(), true, work)?;
        calls.extend(more.into_iter().filter(|call| !found.contains(call)));
    }
    let (names, mut list) = (Call::names(), Vec::with_capacity(calls.len()));
    for call in calls {
        list.push(call.value(&names, work)?);
    }
    Ok(Value::list(list))
}

/// Every call of a text in one of the two ways to read it.
fn seen_as(text: &str, plain: bool, work: &mut Work) -> Fallible<(Vec<Call>, Reading)> {
    let mut seen = Seen {
        calls: Vec::new(),
        words: 0,
        inputs: Vec::new(),
        runs_input: false,
        found: None,
        reading: Reading {
            plain,
            ..Reading::default()
        },
        work,
    };
    seen_calls(text, false, 0, &mut seen)?;
    if !seen.runs_input {
        return Ok((seen.calls, seen.reading));
    }
    // Where a call may run its input, each input is a command line too. The call may be
    // anywhere: an input goes through pipes and files.
    seen.found = Some(seen.calls.iter().cloned().collect());
    // Each text once: what `echo` writes may hold an `echo` that was found already, and
    // `printf` may write the text that it stands in.
    let (mut read, mut written) = (HashSet::default(), 0);
    let mut at = 0;
    while at < seen.inputs.len() {
        let (input, depth) = std::mem::take(&mut seen.inputs[at]);
        let is_written = !matches!(input, Input::Text(_));
        for text in input.texts(seen.work)? {
            // `printf` may write more than the text has, and all of it is held to the
            // length of one text.
            written += if is_written { text.len() } else { 0 };
            seen.work.text_fits(written)?;
            if !read.contains(&text) {
                seen_calls(&text, false, depth + 1, &mut seen)?;
                read.insert(text);
            }
        }
        at += 1;
    }
    Ok((seen.calls, seen.reading))
}

/// The words of a call: of the record that `shell.calls` and `shell.seen` give, or of a
/// list of words.
fn words_of<'a>(given: &Given<'a>) -> Fallible<&'a List> {
    let wrong = || given.wrong(0, "a call, as `shell.calls` gives it, or a list of words");
    match given.value(0) {
        Value::List(words) => Ok(words),
        Value::Record(call) => match call.get_str("words") {
            Some(Value::List(words)) => Ok(words),
            _ => Err(wrong()),
        },
        _ => Err(wrong()),
    }
}

/// The name of an option without its dashes.
fn bare(name: &Text) -> &str {
    name.as_str().trim_start_matches('-')
}

/// What a word that names an option holds of its value.
enum Named<'a> {
    /// The value: the text after `--base=`, or what stands behind the letter, as `main`
    /// in `-bmain`.
    Value(&'a str),
    /// Only the name: the value, where the option takes one, is the next word.
    Alone,
}

/// Every place where an option of a call is given, each with the value that it has
/// there: the text after `--base=`, what stands behind the letter in its own word, or
/// the next word, whatever that begins with. A place has no value where the option
/// stands last. An option of one letter is given where its letter stands among others
/// too, as `f` in `-xvf`, and a short name of more than one letter is refused. The
/// words after `--` are no options.
///
/// Which options take a value is known to the program alone. The one that is asked for
/// is read as one that takes a value, so the word after it is no option, and every
/// other word of dashes is read as an option of its own. Whether an option is given
/// does not hang on that reading: its first place is found before a word is taken for a
/// value.
fn places<'a>(given: &Given<'a>, work: &mut Work) -> Fallible<Vec<Option<&'a str>>> {
    let words = words_of(given)?;
    let long = bare(given.text(1)?);
    let short = given
        .may_text(2)?
        .map(bare)
        .filter(|short| !short.is_empty());
    // A letter is found among the letters of a word, as `f` in `-rf`. A name of more
    // than one would be found inside other names, as `name` in `-iname`.
    if short.is_some_and(|short| short.chars().nth(1).is_some()) {
        return Err(given.fail(
            FailureCode::BadInput,
            "the short name of an option is one letter, as `f`",
        ));
    }
    let text = |word: &'a Value| {
        if let Value::Text(text) = word {
            text.as_str()
        } else {
            ""
        }
    };
    let mut places = Vec::new();
    // The first word is the program.
    let mut rest = words.iter().skip(1).map(text);
    while let Some(word) = rest.next() {
        // A word is gone through for the name, so it counts by its length too.
        work.count(1)?;
        work.through_text(word.len())?;
        if word == "--" {
            break;
        }
        let named = if let Some(name) = word.strip_prefix("--") {
            if long.is_empty() {
                None
            } else if name == long {
                Some(Named::Alone)
            } else {
                name.strip_prefix(long)
                    .and_then(|behind| behind.strip_prefix('='))
                    .map(Named::Value)
            }
        } else if let (Some(letters), Some(short)) = (word.strip_prefix('-'), short) {
            // Alone, before its value, or among other letters, as `f` in `-rf`.
            letters.split_once(short).map(|(_, behind)| {
                if behind.is_empty() {
                    Named::Alone
                } else {
                    Named::Value(behind)
                }
            })
        } else {
            None
        };
        match named {
            Some(Named::Value(value)) => places.push(Some(value)),
            // The next word is the value, and so no option and no end of the options.
            Some(Named::Alone) => {
                let value = rest.next();
                if value.is_some() {
                    work.count(1)?;
                }
                places.push(value);
            }
            None => {}
        }
    }
    Ok(places)
}

/// `shell.flag`: whether an option of a call is given, with a value or without one.
pub(super) fn flag(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    Ok(Value::bool(!places(given, work)?.is_empty()))
}

/// `shell.option`: the value of an option of a call, of the last place where it has
/// one, as most programs read an option that is given several times.
pub(super) fn option(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    Ok(places(given, work)?
        .into_iter()
        .flatten()
        .next_back()
        .map_or(Value::None, Value::text))
}

/// `shell.options`: every value of an option of a call, in their order.
pub(super) fn options(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    Ok(Value::list(
        places(given, work)?
            .into_iter()
            .flatten()
            .map(Value::text)
            .collect(),
    ))
}

/// `shell.quote`: a text as one word of a command line, always in single quotes. So it
/// is that text everywhere, and at the place of the program no variable that is set,
/// no word of the shell and no alias.
pub(super) fn quote(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let text = given.text(0)?;
    work.through_text(text.len())?;
    let text = text.as_str();
    if text.contains('\0') {
        return Err(given.fail(
            FailureCode::BadInput,
            "the text holds the character U+0000, which no word of a command line can hold",
        ));
    }
    work.make_text(text.len() + 2 + 3 * text.matches('\'').count())?;
    Ok(Value::text(quoted(text)))
}

/// A text as one word of a command line. A single quote cannot stand between single
/// quotes: those close, it is written with a backslash, and they open again.
fn quoted(text: &str) -> String {
    let kept = text.replace('\'', "'\\''");
    format!("'{kept}'")
}

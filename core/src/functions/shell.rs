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

use self::here::{Here, Lines};
use super::given::{Given, push};
use crate::failure::{FailureCode, Fallible, Work};
use crate::time::Zone;
use crate::value::{List, Record, Text, Value};
use std::collections::VecDeque;

/// A word of a command line.
#[derive(Debug, Default)]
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

/// A text inside another that the shell would run: `$(…)`, or what stands between
/// backticks.
#[derive(Clone, Copy, Debug)]
struct Run {
    from: usize,
    to: usize,
    /// Whether it stands in brackets. The one that closes is a part of it, since a line
    /// with that bracket may end a here-document.
    brackets: bool,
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
    /// `&&`, `||` and `|`: a call stands on each side.
    Both,
    /// `;`: a call need not follow.
    End,
    /// The end of a line: a call need not follow, and after `&&`, `||` or `|` the call
    /// goes on in the next line.
    Line,
}

#[derive(Debug)]
enum Piece {
    Word(Word),
    /// `&&`, `||`, `|`, `;` and the end of a line.
    Join(Join),
    /// A mark that ends a call and that plain calls do not have: `&`, `|&`, `;;`,
    /// round brackets, and curly brackets that stand alone.
    Break,
    /// `>`, `<` and their kin. The word after it is where it leads, and no argument.
    Redirect,
    /// `<<<`: the word after it is the input of the call.
    Input,
    /// `<<WORD`, with its word: the lines come behind the end of this one.
    Here,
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
}

/// What `$'…'` says whose first quote stands at `at`, and where it is over. A
/// backslash is read in it, unlike in `'…'`: `\'` is a quote and closes nothing, and
/// `\n` the end of a line.
fn ansi_quote(source: &str, at: usize) -> (String, usize) {
    // A shell looks for the end first, and then reads what stands before it: `\c` as the
    // last is itself, and takes no quote.
    let end = closes(source.as_bytes(), at);
    let bytes = &source.as_bytes()[..end];
    // The number that is written with at most so many digits.
    let number = |from: usize, base: u32, most: usize| {
        let digits = bytes.iter().skip(from).take(most);
        let count = digits
            .take_while(|byte| char::from(**byte).is_digit(base))
            .count();
        let written = source.get(from..from + count).unwrap_or("");
        (u32::from_str_radix(written, base).ok(), from + count)
    };
    let (mut said, mut at) = (Vec::new(), at + 1);
    // A character 0 ends the text, and the quote goes on.
    let mut ended = false;
    while let Some(byte) = bytes.get(at) {
        let mut one = [0; 4];
        let kept = bytes.get(at + 1).copied().filter(|_| *byte == b'\\');
        let (text, after): (&[u8], usize) = match kept {
            None => (&bytes[at..=at], at + 1),
            Some(b'\\' | b'\'' | b'"' | b'?') => (&bytes[at + 1..at + 2], at + 2),
            Some(b'a') => (b"\x07", at + 2),
            Some(b'b') => (b"\x08", at + 2),
            Some(b'e' | b'E') => (b"\x1b", at + 2),
            Some(b'f') => (b"\x0c", at + 2),
            Some(b'n') => (b"\n", at + 2),
            Some(b'r') => (b"\r", at + 2),
            Some(b't') => (b"\t", at + 2),
            Some(b'v') => (b"\x0b", at + 2),
            Some(letter @ (b'0'..=b'7' | b'x' | b'u' | b'U')) => {
                let (from, base, most) = match letter {
                    b'x' => (at + 2, 16, 2),
                    b'u' => (at + 2, 16, 4),
                    b'U' => (at + 2, 16, 8),
                    _ => (at + 1, 8, 3),
                };
                let (number, after) = number(from, base, most);
                let is_byte = most < 4;
                match number {
                    None => (&bytes[at..at + 2], at + 2),
                    Some(number) if is_byte => {
                        one[0] = number.to_le_bytes()[0];
                        (&one[..1], after)
                    }
                    Some(number) => {
                        let character = char::from_u32(number).unwrap_or('\u{fffd}');
                        (character.encode_utf8(&mut one).as_bytes(), after)
                    }
                }
            }
            Some(b'c') => match &bytes[at + 2..] {
                [] => (&bytes[at..], at + 2),
                [byte, behind @ ..] => {
                    one[0] = if *byte == b'?' { 0x7f } else { byte & 0x1f };
                    // `\c\\` is one character.
                    let two = *byte == b'\\' && behind.first() == Some(byte);
                    (&one[..1], at + 3 + usize::from(two))
                }
            },
            Some(_) => (&bytes[at..=at], at + 1),
        };
        ended |= text == b"\0";
        if !ended {
            said.extend_from_slice(text);
        }
        at = after;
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

/// What is open while the end of a `$(…)` is looked for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Open {
    /// Double quotes.
    Quotes,
    /// A round bracket.
    Bracket,
    /// A round bracket of arithmetic, `$((` or `((`, where `<<` moves bits.
    Arithmetic,
}

/// Where the round bracket closes that was opened before `from`, or the end of the
/// text. What a shell does not read as a bracket is stepped over: brackets inside it,
/// quotes with the brackets inside them, backslashes, comments and the lines of
/// here-documents, in which a quote opens nothing. What is open is kept in a list and
/// not in calls inside one another, since a text may open as many as it has
/// characters.
fn closing<'a>(source: &'a str, from: usize, lines: &mut Lines<'a>) -> usize {
    let bytes = source.as_bytes();
    // A bracket directly behind another is arithmetic, and so are those inside it, up
    // to the next `$(`.
    let opened = |at: usize, inside: Open| {
        if Marks::at(bytes, at).are(b"((") {
            Open::Arithmetic
        } else {
            inside
        }
    };
    // What is open, the last of it last.
    let mut open = vec![opened(from - 1, Open::Bracket)];
    // The here-documents whose lines are still to come.
    let mut begun = VecDeque::new();
    let mut subscripts = Subscripts::default();
    // Whether a word may begin here: there a `#` begins a comment.
    let mut begins = true;
    let mut at = from;
    while at < bytes.len() {
        let joined = past_joins(bytes, at);
        if joined > at {
            at = joined;
            continue;
        }
        let byte = bytes[at];
        if open.last() == Some(&Open::Quotes) {
            match byte {
                b'\\' => at += 1,
                b'`' => at = closes(bytes, at),
                b'"' => {
                    open.pop();
                    begins = false;
                }
                b'$' if Marks::at(bytes, at).are(b"$(") => {
                    at = Marks::at(bytes, at).end(2) - 1;
                    open.push(opened(at, Open::Bracket));
                    begins = true;
                }
                _ => {}
            }
        } else {
            subscripts.read(bytes, at, begins);
            match byte {
                b'\\' => at += 1,
                b'`' => at = closes(bytes, at),
                b'\'' => {
                    at = bytes[at + 1..]
                        .iter()
                        .position(|byte| *byte == b'\'')
                        .map_or(bytes.len(), |end| at + 1 + end)
                }
                b'$' if Marks::at(bytes, at).are(b"$'") => {
                    at = ansi_quote(source, Marks::at(bytes, at).end(2) - 1).1 - 1;
                }
                b'"' => open.push(Open::Quotes),
                b'#' if begins => {
                    // The rest of the line, whose end is read as any other.
                    at = bytes[at..]
                        .iter()
                        .position(|byte| *byte == b'\n')
                        .map_or(bytes.len(), |end| at + end);
                    continue;
                }
                b'<' if Marks::at(bytes, at).are(b"<<<") => at = Marks::at(bytes, at).end(3) - 1,
                b'<' if Marks::at(bytes, at).are(b"<<") => {
                    let moves_bits =
                        open.last() == Some(&Open::Arithmetic) || subscripts.are_open();
                    let behind = Marks::at(bytes, at).end(2);
                    if let Some((here, end)) = Here::read(source, behind).filter(|_| !moves_bits) {
                        begun.push_back(here);
                        begins = false;
                        at = end;
                        continue;
                    }
                    at = behind - 1;
                }
                b'\n' if !begun.is_empty() => {
                    at = lines.past(&mut begun, at + 1, true, |_, _, _| {});
                    begins = true;
                    continue;
                }
                b'(' => {
                    let mut before = &bytes[..at];
                    while let Some(rest) = before.strip_suffix(b"\\\n") {
                        before = rest;
                    }
                    let begins_anew = matches!(before.last(), Some(b'$' | b'<' | b'>'));
                    let around = open.last().copied().filter(|_| !begins_anew);
                    open.push(opened(at, around.unwrap_or(Open::Bracket)));
                }
                b')' => {
                    open.pop();
                    if open.is_empty() {
                        return at;
                    }
                }
                _ => {}
            }
            begins = matches!(
                byte,
                b' ' | b'\t' | b'\r' | b'\n' | b';' | b'&' | b'|' | b'(' | b')'
            );
        }
        at += 1;
    }
    bytes.len()
}

/// How many square brackets behind a name and `${` are open on a line, as in
/// `a[1<<2]=x`: what stands in them is arithmetic, and `<<` moves bits there.
#[derive(Default)]
struct Subscripts {
    /// Those of a name. A blank ends them: `a[b <<EOF` is a word and a here-document.
    names: usize,
    /// Those of `${…}`, and the `${` itself.
    values: usize,
}

impl Subscripts {
    /// Reads one character outside quotes. A `[` that begins a word is the program of
    /// that name.
    fn read(&mut self, bytes: &[u8], at: usize, begins: bool) {
        match bytes[at] {
            b'[' if self.values > 0 => self.values += 1,
            b'[' if !begins => self.names += 1,
            b'{' if at > 0 && bytes[at - 1] == b'$' => self.values += 1,
            b']' if self.names > 0 => self.names -= 1,
            b']' | b'}' => self.values = self.values.saturating_sub(1),
            b' ' | b'\t' => self.names = 0,
            b'\n' => *self = Self::default(),
            _ => {}
        }
    }

    fn are_open(&self) -> bool {
        self.names + self.values > 0
    }
}

/// What stands in the text at `$(`, `<(`, `>(` or a backtick: the text inside it, which
/// the shell would run, and where it is over. Of arithmetic, `$((…))`, the text inside
/// keeps the first bracket as well: two say what it is.
fn inside<'a>(source: &'a str, at: usize, lines: &mut Lines<'a>) -> (Run, usize) {
    let bytes = source.as_bytes();
    let past = |end: usize| (end + 1).min(bytes.len());
    if bytes[at] == b'`' {
        let end = closes(bytes, at);
        let run = Run {
            from: (at + 1).min(end),
            to: end,
            brackets: false,
        };
        return (run, past(end));
    }
    let marks = Marks::at(bytes, at);
    let from = marks.end(2);
    let after = past(closing(source, from, lines));
    let run = Run {
        from: from - usize::from(marks.bytes[2] == b'('),
        to: after,
        brackets: true,
    };
    (run, after)
}

/// Reads a command line into its pieces, and says whether a quote or a backslash at
/// its end was left open. `brackets` says that it is the text of a `$(…)`.
fn pieces(source: &str, brackets: bool) -> (Vec<Piece>, bool) {
    let bytes = source.as_bytes();
    let (mut pieces, mut open) = (Vec::new(), false);
    let mut word: Option<Word> = None;
    let mut at = 0;
    // Ends the word that is being read, if there is one.
    fn end(source: &str, word: &mut Option<Word>, at: usize, pieces: &mut Vec<Piece>) {
        if let Some(mut word) = word.take() {
            word.to = at;
            // A curly bracket that stands alone opens or closes a group of calls.
            let written = source[word.from..at].trim_end_matches("\\\n");
            let alone = matches!(written, "{" | "}");
            pieces.push(if alone {
                Piece::Break
            } else {
                Piece::Word(word)
            });
        }
    }
    // What stands in the text from `$(`, `<(`, `>(` or a backtick to where it closes:
    // it is kept as it is written, and what is inside is noted as a text that the shell
    // would run.
    fn substitution<'a>(
        source: &'a str,
        word: &mut Word,
        at: usize,
        lines: &mut Lines<'a>,
    ) -> usize {
        let (text, after) = inside(source, at, lines);
        word.computed = true;
        word.run.push(text);
        word.text.push_str(&source[at..after]);
        after
    }
    let mut lines = Lines::of(source);
    // The here-documents whose lines are still to come, and what says that `<<` begins
    // none: how many brackets of arithmetic are open, and those behind a name.
    let mut begun: VecDeque<Here> = VecDeque::new();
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
            ' ' | '\t' | '\r' => {
                end(source, &mut word, at, &mut pieces);
                at += 1;
            }
            '\n' => {
                end(source, &mut word, at, &mut pieces);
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
                end(source, &mut word, at, &mut pieces);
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
                    [b'|', ..] => (Piece::Join(Join::Both), 1),
                    [b';', ..] => (Piece::Join(Join::End), 1),
                    _ => (Piece::Break, 1),
                };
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
                at = substitution(source, word, at, &mut lines);
            }
            '<' | '>' => {
                // Digits that stand directly before it say which stream it leads, and
                // are no word.
                let number = word.as_ref().is_some_and(|word| {
                    !word.computed
                        && source[word.from..at]
                            .bytes()
                            .all(|byte| byte.is_ascii_digit())
                });
                if number {
                    word = None;
                } else {
                    end(source, &mut word, at, &mut pieces);
                }
                let marks = Marks::at(bytes, at);
                if marks.are(b"<<<") {
                    pieces.push(Piece::Input);
                    at = marks.end(3);
                    continue;
                }
                if marks.are(b"<<")
                    && arithmetic == 0
                    && !subscripts.are_open()
                    && let Some((here, behind)) = Here::read(source, marks.end(2))
                {
                    begun.push_back(here);
                    pieces.push(Piece::Here);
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
                                '`' => at = substitution(source, word, at, &mut lines),
                                '$' if Marks::at(bytes, at).are(b"$(") => {
                                    at = substitution(source, word, at, &mut lines)
                                }
                                '$' => {
                                    word.computed = true;
                                    word.text.push('$');
                                    at += 1;
                                }
                                inside => {
                                    word.text.push(inside);
                                    at += inside.len_utf8();
                                }
                            }
                        }
                    }
                    '`' => at = substitution(source, word, at, &mut lines),
                    '$' if Marks::at(bytes, at).are(b"$(") => {
                        at = substitution(source, word, at, &mut lines)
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
                    '$' | '*' | '?' | '[' | '{' | '}' => {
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
    end(source, &mut word, at.min(bytes.len()), &mut pieces);
    (pieces, open)
}

/// Whether a word, as it is written, gives a variable a value: `NAME=…`.
fn assigns(source: &str, word: &Word) -> bool {
    let written = source[word.from..word.to].replace("\\\n", "");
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

/// A call that was found: its words, and where it stands in its text.
struct Call {
    words: Vec<String>,
    text: String,
}

impl Call {
    fn of(source: &str, words: &[Word]) -> Self {
        let (from, to) = (
            words.first().map_or(0, |word| word.from),
            words.last().map_or(0, |word| word.to),
        );
        Self {
            words: words.iter().map(|word| word.text.clone()).collect(),
            text: source[from..to].to_owned(),
        }
    }

    /// The call as a record: `{program, words, text}`.
    fn value(self, work: &mut Work) -> Fallible<Value> {
        work.make_list(self.words.len())?;
        work.through_text(self.text.len())?;
        let mut record = Record::default();
        record.set(
            "program".into(),
            Value::text(self.words.first().map_or("", String::as_str)),
        );
        record.set(
            "words".into(),
            Value::list(self.words.into_iter().map(Value::text).collect()),
        );
        record.set("text".into(), Value::text(self.text));
        Ok(Value::Record(record))
    }
}

/// The plain calls of a command line, or why it is more than plain calls.
fn plain_calls(source: &str) -> Result<Vec<Call>, String> {
    let (pieces, open) = pieces(source, false);
    if open {
        return Err("a quote is left open".to_owned());
    }
    let (mut calls, mut words) = (Vec::new(), Vec::<Word>::new());
    let mut needs_call = false;
    let close = |words: &mut Vec<Word>, calls: &mut Vec<Call>| {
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
            calls.push(Call::of(source, words));
            words.clear();
        }
        Ok(())
    };
    for piece in pieces {
        match piece {
            Piece::Word(word) if word.computed => {
                return Err(format!(
                    "the shell computes the word `{}`",
                    &source[word.from..word.to]
                ));
            }
            Piece::Word(word) if words.is_empty() && assigns(source, &word) => {
                return Err(format!(
                    "`{}` sets a variable for the call",
                    &source[word.from..word.to]
                ));
            }
            Piece::Word(word) => {
                words.push(word);
                needs_call = false;
            }
            Piece::Join(Join::Line) if words.is_empty() => {}
            Piece::Join(join) => {
                if words.is_empty() && (join == Join::Both || needs_call) {
                    return Err("a call is missing beside `&&`, `||` or `|`".to_owned());
                }
                close(&mut words, &mut calls)?;
                needs_call = join == Join::Both;
            }
            Piece::Break => {
                return Err(
                    "it holds `&`, a bracket or another mark that plain calls do not have"
                        .to_owned(),
                );
            }
            Piece::Redirect | Piece::Input | Piece::Here | Piece::Lines(..) => {
                return Err("it leads a stream to or from a file".to_owned());
            }
            Piece::Comment => return Err("it holds a comment".to_owned()),
        }
    }
    if needs_call {
        return Err("a call is missing after `&&`, `||` or `|`".to_owned());
    }
    close(&mut words, &mut calls)?;
    if calls.is_empty() {
        return Err("it holds no call".to_owned());
    }
    Ok(calls)
}

/// How deep texts that run inside one another are looked into.
const DEEPEST: u32 = 8;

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
    /// The inputs of calls that the text writes: the lines of each here-document and
    /// the word behind each `<<<`, with how deep each stands.
    inputs: Vec<(String, u32)>,
    /// Whether a call may run its input as a command line.
    runs_input: bool,
    work: &'w mut Work,
}

/// Every call that is written in a text, which is that of a `$(…)` where `brackets`
/// says so.
fn seen_calls(source: &str, brackets: bool, depth: u32, seen: &mut Seen<'_>) -> Fallible<()> {
    seen.work.through_text(source.len())?;
    let (pieces, _) = pieces(source, brackets);
    let mut words: Vec<Word> = Vec::new();
    // Whether the next word is where a stream leads, and whether it is an input itself.
    let mut target = None;
    for piece in pieces {
        match piece {
            Piece::Word(word) => {
                if let Some(is_input) = target.take() {
                    // Where a stream leads is no argument, and may still run a text.
                    seen_inside(source, &word, depth, seen)?;
                    if is_input {
                        seen.work.through_text(word.text.len())?;
                        seen.inputs.push((word.text, depth));
                    }
                } else {
                    words.push(word);
                }
            }
            Piece::Join(_) | Piece::Break => {
                target = None;
                seen_call(source, &std::mem::take(&mut words), depth, seen)?;
            }
            Piece::Redirect => target = Some(false),
            Piece::Input => target = Some(true),
            Piece::Here | Piece::Comment => {}
            Piece::Lines(here, from, to) => {
                let lines = here.lines(&source[from..to]);
                seen.work.through_text(lines.len())?;
                if !here.quoted && depth < DEEPEST {
                    for run in here::run_among(&lines) {
                        seen_calls(&lines[run.from..run.to], run.brackets, depth + 1, seen)?;
                    }
                }
                seen.inputs.push((lines, depth));
            }
        }
    }
    seen_call(source, &words, depth, seen)
}

/// The calls in the texts that a word would run.
fn seen_inside(source: &str, word: &Word, depth: u32, seen: &mut Seen<'_>) -> Fallible<()> {
    if depth < DEEPEST {
        for run in &word.run {
            seen_calls(&source[run.from..run.to], run.brackets, depth + 1, seen)?;
        }
    }
    Ok(())
}

/// One call of a text, and the calls that it holds.
fn seen_call(source: &str, words: &[Word], depth: u32, seen: &mut Seen<'_>) -> Fallible<()> {
    for word in words {
        seen_inside(source, word, depth, seen)?;
    }
    // What stands before the program: variables that are set, and words of the shell.
    let before = words
        .iter()
        .take_while(|word| assigns(source, word) || BEFORE_A_CALL.contains(&word.text.as_str()))
        .count();
    let words = &words[before..];
    let Some(first) = words.first() else {
        return Ok(());
    };
    if NO_PROGRAM.contains(&first.text.as_str()) {
        return Ok(());
    }
    seen.work.list_fits(seen.calls.len() + 1)?;
    seen.work.count(1)?;
    seen.calls.push(Call::of(source, words));
    if depth >= DEEPEST {
        return Ok(());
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
    } else if program == "eval" {
        seen_joined(rest, depth, seen)?;
    } else if program == "ssh" {
        // After the options and the host, the words are a command line of the host.
        let command = Head::of(rest, &SSH).rest;
        seen_joined(command.get(SSH.before..).unwrap_or(&[]), depth, seen)?;
    } else if program == "find" {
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
                seen_call(source, &command[..length], depth + 1, seen)?;
                at += length;
            }
        }
    } else if let Some(runner) = RUNNERS.iter().find(|runner| runner.name == program) {
        seen_command(source, runner, rest, depth, seen)?;
    }
    Ok(())
}

/// The calls of words that a shell is handed as one text.
fn seen_joined(words: &[Word], depth: u32, seen: &mut Seen<'_>) -> Fallible<()> {
    let text: Vec<&str> = words.iter().map(|word| word.text.as_str()).collect();
    seen_calls(&text.join(" "), false, depth + 1, seen)
}

/// The command that a program runs after its own options, and the calls that it holds.
/// The words are those after the name of the program.
fn seen_command(
    source: &str,
    runner: &Runner,
    words: &[Word],
    depth: u32,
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
            if depth >= DEEPEST {
                return Ok(());
            }
            let words: Vec<Word> = (pieces(&text, false).0.into_iter())
                .filter_map(|piece| match piece {
                    Piece::Word(word) => Some(word),
                    _ => None,
                })
                .collect();
            return seen_command(&text, runner, &words, depth + 1, seen);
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
        return seen_joined(command, depth, seen);
    }
    seen_call(source, command, depth + 1, seen)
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

/// `shell.calls`: a command line as a list of `{program, words, text}`, where it is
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
    let mut list = Vec::new();
    for call in calls {
        let call = call.value(work)?;
        push(&mut list, call, work)?;
    }
    Ok(Value::list(list))
}

/// `shell.seen`: every call whose words are written in the text.
pub(super) fn seen(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let text = given.text(0)?;
    let mut seen = Seen {
        calls: Vec::new(),
        inputs: Vec::new(),
        runs_input: false,
        work,
    };
    seen_calls(text.as_str(), false, 0, &mut seen)?;
    // Where a call may run its input, each input is a command line too. The call may be
    // anywhere: an input goes through pipes and files.
    let mut at = 0;
    while seen.runs_input && at < seen.inputs.len() {
        let (input, depth) = std::mem::take(&mut seen.inputs[at]);
        if depth < DEEPEST {
            seen_calls(&input, false, depth + 1, &mut seen)?;
        }
        at += 1;
    }
    let calls = seen.calls;
    let mut list = Vec::with_capacity(calls.len());
    for call in calls {
        list.push(call.value(work)?);
    }
    Ok(Value::list(list))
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
    // A single quote cannot stand between single quotes: those close, it is written
    // with a backslash, and they open again.
    work.make_text(text.len() + 2 + 3 * text.matches('\'').count())?;
    let kept = text.replace('\'', "'\\''");
    Ok(Value::text(format!("'{kept}'")))
}

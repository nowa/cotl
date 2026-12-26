//! Here-documents: the input of a call that is written among the lines of its text.
//!
//! `<<WORD` has its lines from the next line of the command line on, up to the line
//! that is WORD. A shell reads no word and no quote in them, so a reader that knows
//! nothing of them takes their lines for calls, and one `'` among them for a quote
//! that opens: what stands behind it is then hidden.

use super::{Marks, Reading, Run, ansi_quote, inside, past_joins};
use crate::tables::HashMap;
use std::borrow::Cow;
use std::collections::VecDeque;

/// A here-document whose lines are still to come: what stands behind `<<`.
#[derive(Debug)]
pub(super) struct Here {
    /// The line that ends it: its WORD without quotes and backslashes.
    word: String,
    /// Whether a part of WORD is quoted. The shell then runs nothing in its lines, and
    /// a backslash at the end of one joins it to no other.
    pub(super) quoted: bool,
    /// Whether it is `<<-`: the tabs at the head of its lines are no part of them.
    tabs: bool,
}

impl Here {
    /// Reads what stands behind `<<`: the here-document that it begins and where its
    /// WORD ends, or nothing where no WORD stands there.
    pub(super) fn read(source: &str, behind: usize) -> Option<(Self, usize)> {
        let bytes = source.as_bytes();
        let mut at = past_joins(bytes, behind);
        let tabs = bytes.get(at) == Some(&b'-');
        at = past_joins(bytes, at + usize::from(tabs));
        while matches!(bytes.get(at), Some(b' ' | b'\t')) {
            at = past_joins(bytes, at + 1);
        }
        let (mut word, mut quoted, begins) = (String::new(), false, at);
        // How many brackets of a `$(…)` are open. A shell takes it into WORD as it is
        // written, and runs nothing of it.
        let mut open = 0_usize;
        while let Some(next) = source[at..].chars().next() {
            match next {
                '\\' if bytes.get(at + 1) == Some(&b'\n') => at += 2,
                '\n' => break,
                ' ' | '\t' | ';' | '&' | '|' | '(' | ')' | '<' | '>' if open == 0 => break,
                '\'' => {
                    let rest = &source[at + 1..];
                    let end = rest.find('\'').unwrap_or(rest.len());
                    word.push_str(&rest[..end]);
                    (quoted, at) = (true, (at + end + 2).min(source.len()));
                }
                '"' => {
                    at += 1;
                    quoted = true;
                    while let Some(within) = source[at..].chars().next() {
                        at += within.len_utf8();
                        match (within, bytes.get(at)) {
                            ('"', _) => break,
                            ('\\', Some(b'\n')) => at += 1,
                            ('\\', Some(b'"' | b'\\' | b'$' | b'`')) => {
                                word.push(char::from(bytes[at]));
                                at += 1;
                            }
                            _ => word.push(within),
                        }
                    }
                }
                '\\' => {
                    at += 1;
                    quoted = true;
                    if let Some(kept) = source[at..].chars().next() {
                        word.push(kept);
                        at += kept.len_utf8();
                    }
                }
                '$' if Marks::at(bytes, at).are(b"$'") => {
                    let (said, end) = ansi_quote(source, Marks::at(bytes, at).end(2) - 1);
                    word.push_str(&said);
                    (quoted, at) = (true, end);
                }
                // The `$` of `$"…"` is no part of the word.
                '$' if Marks::at(bytes, at).are(b"$\"") => at += 1,
                '$' if Marks::at(bytes, at).are(b"$(") => {
                    word.push_str("$(");
                    open += 1;
                    at = Marks::at(bytes, at).end(2);
                }
                other => {
                    match other {
                        '(' => open += 1,
                        ')' => open -= 1,
                        _ => {}
                    }
                    word.push(other);
                    at += other.len_utf8();
                }
            }
        }
        let here = Self { word, quoted, tabs };
        (at > begins).then_some((here, at))
    }

    /// Its lines as the call gets them.
    pub(super) fn lines(&self, written: &str) -> String {
        if !self.tabs {
            return written.to_owned();
        }
        let lines = written.split_inclusive('\n');
        lines.map(|line| line.trim_start_matches('\t')).collect()
    }
}

/// The lines of a text, each of which may end a here-document. It is ended by the
/// first line behind it that is its word, and a text may begin as many as it has lines
/// and end none of them. So the lines are put in order once, when the first is looked
/// for, and each word is looked for there.
pub(super) struct Lines<'a> {
    source: &'a str,
    /// The lines as the four kinds of a here-document have them: with those joined
    /// that a backslash joins, or not, and without the tabs at their head, or with them.
    tables: [Option<Table<'a>>; 4],
    /// Whether a here-document without its end was given already.
    endless: bool,
}

/// How a line ends a here-document.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Ends {
    /// It is the word, and nothing more.
    Whole,
    /// It begins with the word, and a `)` stands behind that anywhere. Inside `$(…)` a
    /// shell takes such a line as well, and the command line goes on behind the word.
    Closes,
}

/// The lines of a text in the order of their characters.
struct Table<'a> {
    /// Each line with its end, `\n`, and where it begins in the text.
    lines: Vec<(Cow<'a, str>, usize)>,
    /// What was looked for already, with where each line that it found begins.
    found: HashMap<(String, Ends), Vec<usize>>,
}

impl<'a> Table<'a> {
    fn of(source: &'a str, joined: bool, tabs: bool) -> Self {
        let (mut lines, mut begins) = (Vec::new(), 0);
        while begins < source.len() {
            let (mut line, mut at) = (Cow::Borrowed(""), begins);
            loop {
                let rest = &source[at..];
                let end = rest.find('\n').map_or(rest.len(), |end| end + 1);
                let (part, before) = (&rest[..end], rest[..end].trim_end_matches('\n'));
                at += end;
                let backslashes = before.len() - before.trim_end_matches('\\').len();
                let goes_on = joined && backslashes % 2 == 1 && at < source.len();
                let part = if goes_on {
                    &before[..before.len() - 1]
                } else {
                    part
                };
                if line.is_empty() {
                    line = Cow::Borrowed(part);
                } else {
                    line.to_mut().push_str(part);
                }
                if !goes_on {
                    break;
                }
            }
            // The last line of a text may have no end.
            if !line.ends_with('\n') {
                line.to_mut().push('\n');
            }
            if tabs {
                line = match line {
                    Cow::Borrowed(line) => Cow::Borrowed(line.trim_start_matches('\t')),
                    Cow::Owned(line) => Cow::Owned(line.trim_start_matches('\t').to_owned()),
                };
            }
            lines.push((line, begins));
            begins = at;
        }
        crate::order::all(&mut lines);
        Self {
            lines,
            found: HashMap::default(),
        }
    }

    /// Where the first line from `from` on begins that ends a here-document so.
    fn first(&mut self, word: &str, ends: Ends, from: usize) -> Option<usize> {
        let lines = &self.lines;
        let asked = (word.to_owned(), ends);
        let begins = self.found.entry(asked).or_insert_with(|| {
            let before = lines.partition_point(|(line, _)| &**line < word);
            let mut begins: Vec<usize> = lines[before..]
                .iter()
                .take_while(|(line, _)| line.starts_with(word))
                .filter(|(line, _)| match ends {
                    Ends::Whole => line.len() == word.len() + 1,
                    Ends::Closes => line.rfind(')').is_some_and(|at| at >= word.len()),
                })
                .map(|(_, begins)| *begins)
                .collect();
            crate::order::all(&mut begins);
            begins
        });
        let at = begins.partition_point(|begins| *begins < from);
        begins.get(at).copied()
    }
}

impl<'a> Lines<'a> {
    pub(super) fn of(source: &'a str) -> Self {
        Self {
            source,
            tables: [None, None, None, None],
            endless: false,
        }
    }

    /// Where the text goes on behind `key`, with which the line at `from` begins as the
    /// here-document has its lines, or nothing where it does not begin so, or where
    /// more than `joins` lines are joined in it.
    fn behind(&self, here: &Here, from: usize, key: &str, mut joins: usize) -> Option<usize> {
        let bytes = self.source.as_bytes();
        let (mut at, mut tabs) = (from, here.tabs);
        for wanted in key.bytes() {
            loop {
                match bytes.get(at) {
                    Some(b'\\') if !here.quoted && bytes.get(at + 1) == Some(&b'\n') => {
                        joins = joins.checked_sub(1)?;
                        at += 2;
                    }
                    Some(b'\t') if tabs => at += 1,
                    Some(byte) if *byte == wanted => {
                        at += 1;
                        break;
                    }
                    // The last line of a text may have no end.
                    None if wanted == b'\n' => return Some(at),
                    _ => return None,
                }
            }
            tabs = false;
        }
        Some(at)
    }

    /// The first line from `from` on that ends a here-document, `inside` where it
    /// stands in `$(…)`: where it begins, and where the command line goes on.
    fn end(&mut self, here: &Here, from: usize, inside: bool) -> Option<(usize, usize)> {
        // A comment is over at the end of its line, with a backslash before it too, and
        // the line behind it is no part of it. The table has the two as one line. The
        // joins are bounded, since a text may ask this at one place many times.
        let is_rest = !here.quoted && self.source[..from].ends_with("\\\n");
        let asked = [Some(Ends::Whole), inside.then_some(Ends::Closes)];
        let found = asked.into_iter().flatten().filter_map(|ends| {
            // Of the line behind a comment, a bracket is seen that stands directly
            // behind the word.
            let (key, kept) = match ends {
                Ends::Whole => (format!("{}\n", here.word), 0),
                Ends::Closes => (format!("{})", here.word), 1),
            };
            if is_rest && let Some(behind) = self.behind(here, from, &key, 64) {
                return Some((from, behind - kept));
            }
            let source = self.source;
            let table = &mut self.tables[usize::from(here.quoted) * 2 + usize::from(here.tabs)];
            let begins = table
                .get_or_insert_with(|| Table::of(source, !here.quoted, here.tabs))
                .first(&here.word, ends, from)?;
            let key = &key[..key.len() - kept];
            let behind = self.behind(here, begins, key, usize::MAX)?;
            Some((begins, behind))
        });
        found.min()
    }

    /// Goes past the lines of the here-documents that were begun on the line before
    /// `from`, which have theirs in turn. Each is given with where its lines stand.
    /// Gives where the command line goes on. Where that is in the line that ends one, since
    /// a bracket stands behind the word, the others have their lines behind that line, and
    /// stay in `begun`.
    ///
    /// Where the line that ends one is missing, a shell takes the rest of the text for
    /// its lines, and says so. The writer may have meant another end, so what follows
    /// is both: it is given as the lines, and the command line goes on with it as
    /// well. That is done for the first such one. The shell comes to no other, and a
    /// text with thousands of them would be gone through as many times.
    pub(super) fn past(
        &mut self,
        begun: &mut VecDeque<Here>,
        from: usize,
        inside: bool,
        mut each: impl FnMut(Here, usize, usize),
    ) -> usize {
        let mut at = from;
        while let Some(here) = begun.pop_front() {
            if let Some((begins, goes_on)) = self.end(&here, at, inside) {
                each(here, at, begins);
                at = goes_on;
                if goes_on == begins || self.source.as_bytes()[goes_on - 1] != b'\n' {
                    break;
                }
            } else if !std::mem::replace(&mut self.endless, true) {
                each(here, at, self.source.len());
            }
        }
        at
    }
}

/// The texts among the lines of a here-document that the shell runs before it hands
/// them over, where no part of its WORD is quoted: `$(…)` and what stands between
/// backticks. A quote opens nothing there, and a backslash keeps what follows it.
pub(super) fn run_among(lines: &str, reading: &mut Reading) -> Vec<Run> {
    let bytes = lines.as_bytes();
    let mut of_lines = Lines::of(lines);
    let (mut run, mut at) = (Vec::new(), 0);
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            b'$' if !Marks::at(bytes, at).run(true) => at += 1,
            b'$' | b'`' => {
                let (text, after) = inside(lines, at, false, &mut of_lines, reading);
                run.push(text);
                at = after;
            }
            _ => at += 1,
        }
    }
    run
}

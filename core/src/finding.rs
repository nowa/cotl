//! What a reader says of a file: an error or a warning, as data.
//!
//! A finding is written for the person who reads it and for the agent that wrote the
//! file: where it stands, a code that stays the same, a message, a hint, and the text of
//! the fix where the fix is mechanical (RFC 0017, "The tool").

use crate::json;
use crate::span::{Lines, Position, Span};

/// How much a finding weighs: a file with an error is not loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Level {
    /// The file is not loaded.
    Error,
    /// The file is loaded, and something in it is likely not what was meant.
    Warning,
}

impl Level {
    /// The word of the level, as `--json` prints it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
        }
    }
}

/// The code of a finding. A code keeps its meaning within a version of the language.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Code {
    /// The text is not of the grammar.
    Syntax,
    /// The place does not take this: a name that it does not mount, or a part of the
    /// language above its level.
    NotHere,
    /// No fact, and no name of the file, has this name.
    NoFact,
    /// No function has this name.
    NoFunction,
    /// No event has this name.
    NoEvent,
    /// No action has this name.
    NoAction,
    /// A wrong number of arguments, or a wrong kind that shows in the text.
    BadArguments,
    /// The event does not take this answer.
    BadAnswer,
    /// An example does not hold.
    BadExample,
    /// A function, an action or a file reaches itself.
    Cycle,
    /// A text in double quotes holds a name in braces, and no `f` stands before it.
    PlainBraces,
    /// `??` after a fact that always has a value.
    NeverNone,
    /// A text in single quotes that is nothing but `\n` and `\t`.
    RawEscape,
    /// A `defer` that is the last step of its block.
    DeferLast,
    /// A `while` whose steps wait and use no action.
    Polling,
    /// A step that begins with a word of the language which is also an action of the file.
    StepWord,
    /// A written command for a shell, with `-c` and then a text with values in it.
    ShellPlaceholder,
}

impl Code {
    /// The code as it is printed.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Syntax => "syntax",
            Self::NotHere => "not_here",
            Self::NoFact => "no_fact",
            Self::NoFunction => "no_function",
            Self::NoEvent => "no_event",
            Self::NoAction => "no_action",
            Self::BadArguments => "bad_arguments",
            Self::BadAnswer => "bad_answer",
            Self::BadExample => "bad_example",
            Self::Cycle => "cycle",
            Self::PlainBraces => "plain_braces",
            Self::NeverNone => "never_none",
            Self::RawEscape => "raw_escape",
            Self::DeferLast => "defer_last",
            Self::Polling => "polling",
            Self::StepWord => "step_word",
            Self::ShellPlaceholder => "shell_placeholder",
        }
    }
}

/// A finding while the reader works: its place is still a span of bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Found {
    pub(crate) span: Span,
    pub(crate) level: Level,
    pub(crate) code: Code,
    pub(crate) message: String,
    pub(crate) hint: Option<String>,
    pub(crate) nearest: Vec<String>,
    pub(crate) fix: Option<String>,
}

impl Found {
    pub(crate) fn error(code: Code, span: Span, message: impl Into<String>) -> Self {
        Self {
            span,
            level: Level::Error,
            code,
            message: message.into(),
            hint: None,
            nearest: Vec::new(),
            fix: None,
        }
    }

    pub(crate) fn warning(code: Code, span: Span, message: impl Into<String>) -> Self {
        Self {
            span,
            level: Level::Warning,
            code,
            message: message.into(),
            hint: None,
            nearest: Vec::new(),
            fix: None,
        }
    }

    /// An error of the grammar.
    pub(crate) fn syntax(span: Span, message: impl Into<String>) -> Self {
        Self::error(Code::Syntax, span, message)
    }

    pub(crate) fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// The names that are closest to the one that was not found.
    pub(crate) fn nearest(mut self, nearest: Vec<String>) -> Self {
        self.nearest = nearest;
        self
    }

    /// The text to put in the place of the finding's span.
    pub(crate) fn fix(mut self, fix: impl Into<String>) -> Self {
        self.fix = Some(fix.into());
        self
    }

    pub(crate) fn place(self, lines: &Lines<'_>) -> Finding {
        Finding {
            start: lines.position(self.span.start),
            end: lines.position(self.span.end),
            bytes: (self.span.start, self.span.end),
            level: self.level,
            code: self.code,
            message: self.message,
            hint: self.hint,
            nearest: self.nearest,
            fix: self.fix,
        }
    }
}

/// The most errors that one file gives, and the most warnings. A text that is no cotl
/// at all is then told so a hundred times and no more, and the time to read it stays in
/// proportion to it.
pub(crate) const MOST: usize = 100;

/// The findings of one file as they are made: [`MOST`] errors at the most, and [`MOST`]
/// warnings. The two are counted apart, so that the warnings of a file, however many,
/// never stand in the place of an error: a file in which an error was found has one
/// among its findings.
#[derive(Debug, Default)]
pub(crate) struct Kept {
    found: Vec<Found>,
    /// How many of them are errors.
    errors: usize,
}

impl Kept {
    /// What an earlier reading of the file kept.
    pub(crate) fn of(found: Vec<Found>) -> Self {
        let errors = found.iter().filter(|found| found.level == Level::Error);
        let errors = errors.count();
        Self { found, errors }
    }

    /// Keeps a finding, unless the file has its hundred of that level.
    pub(crate) fn keep(&mut self, found: Found) {
        let (of_level, error) = match found.level {
            Level::Error => (self.errors, 1),
            Level::Warning => (self.found.len() - self.errors, 0),
        };
        if of_level < MOST {
            self.errors += error;
            self.found.push(found);
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.found.len()
    }

    /// Takes back what was kept after there were `len`: what was read then is read
    /// again as something else.
    pub(crate) fn truncate(&mut self, len: usize) {
        let back = self.found.drain(len.min(self.found.len())..);
        self.errors -= back.filter(|found| found.level == Level::Error).count();
    }

    /// The finding that was kept last.
    pub(crate) fn last_mut(&mut self) -> Option<&mut Found> {
        self.found.last_mut()
    }

    /// What is kept, to say more in one of them. The level of none is changed.
    pub(crate) fn iter_mut(&mut self) -> impl Iterator<Item = &mut Found> {
        self.found.iter_mut()
    }

    /// Whether the file has its hundred errors: no further one is kept.
    pub(crate) fn full(&self) -> bool {
        self.errors >= MOST
    }

    /// The findings in the order of the text.
    pub(crate) fn in_order(mut self) -> Vec<Found> {
        self.found
            .sort_by_key(|found| (found.span.start, found.span.end));
        self.found
    }
}

/// An error or a warning of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    /// Where it begins.
    pub start: Position,
    /// Where it ends: the place past its last character.
    pub end: Position,
    /// The same part in bytes of the text, for a tool that holds the text.
    pub bytes: (u32, u32),
    /// An error or a warning.
    pub level: Level,
    /// The code.
    pub code: Code,
    /// What is wrong, in a sentence.
    pub message: String,
    /// What to write instead, in words.
    pub hint: Option<String>,
    /// Where a name was not found, the names that are closest to it, the closest first.
    pub nearest: Vec<String>,
    /// The text to put in the place of the part from `start` to `end`, where the fix is
    /// mechanical. An empty text takes the part away.
    pub fix: Option<String>,
}

impl Finding {
    /// Whether the file is not loaded because of it.
    pub fn is_error(&self) -> bool {
        self.level == Level::Error
    }

    /// The finding as one line of JSON, an object with `kind` as `finding`.
    pub fn to_json(&self, file: &str) -> String {
        let mut out = String::from("{\"kind\": \"finding\", \"file\": ");
        json::write_text(&mut out, file);
        for (name, number) in [
            ("line", self.start.line),
            ("column", self.start.column),
            ("end_line", self.end.line),
            ("end_column", self.end.column),
        ] {
            out.push_str(&format!(", \"{name}\": {number}"));
        }
        let text = |out: &mut String, name: &str, text: Option<&str>| {
            if let Some(text) = text {
                out.push_str(&format!(", \"{name}\": "));
                json::write_text(out, text);
            }
        };
        text(&mut out, "level", Some(self.level.as_str()));
        text(&mut out, "code", Some(self.code.as_str()));
        text(&mut out, "message", Some(&self.message));
        text(&mut out, "hint", self.hint.as_deref());
        if !self.nearest.is_empty() {
            out.push_str(", \"nearest\": [");
            for (at, name) in self.nearest.iter().enumerate() {
                if at > 0 {
                    out.push_str(", ");
                }
                json::write_text(&mut out, name);
            }
            out.push(']');
        }
        text(&mut out, "fix", self.fix.as_deref());
        out.push('}');
        out
    }

    /// The text with the fix put in, or nothing where the finding has no fix.
    pub fn fixed(&self, source: &str) -> Option<String> {
        let fix = self.fix.as_deref()?;
        let (start, end) = (self.bytes.0 as usize, self.bytes.1 as usize);
        let (before, after) = (source.get(..start)?, source.get(end..)?);
        Some(format!("{before}{fix}{after}"))
    }

    /// The text with the fixes of several findings put in, and those whose fix was put
    /// in, in the order of the text. A finding without a fix is passed over. So is one
    /// whose part begins before the end of a part that was already changed, or where
    /// another began: its fix was worked out for a text that is no longer there, and it
    /// is found again in the text that is given, where it still holds.
    pub fn fixed_all<'f>(source: &str, findings: &[&'f Self]) -> (String, Vec<&'f Self>) {
        let mut ordered: Vec<&'f Self> = findings
            .iter()
            .copied()
            .filter(|finding| {
                let (start, end) = (finding.bytes.0 as usize, finding.bytes.1 as usize);
                finding.fix.is_some() && start <= end && source.get(start..end).is_some()
            })
            .collect();
        ordered.sort_by_key(|finding| finding.bytes);
        let (mut text, mut put_in) = (String::with_capacity(source.len()), Vec::new());
        // The end of the last part that was changed, and where that part began.
        let (mut done, mut began) = (0usize, None);
        for finding in ordered {
            let (start, end) = (finding.bytes.0 as usize, finding.bytes.1 as usize);
            if start < done || began == Some(start) {
                continue;
            }
            text.push_str(&source[done..start]);
            text.push_str(finding.fix.as_deref().unwrap_or_default());
            (done, began) = (end, Some(start));
            put_in.push(finding);
        }
        text.push_str(&source[done..]);
        (text, put_in)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finding_is_a_line_of_json() {
        let source = "let a = b && c\n";
        let found = Found::syntax(Span::new(10, 12), "`&&` is `and`").fix("and");
        let finding = found.place(&Lines::new(source));
        assert_eq!(
            finding.to_json("a \"file\".cotl"),
            "{\"kind\": \"finding\", \"file\": \"a \\\"file\\\".cotl\", \"line\": 1, \"column\": 11, \
             \"end_line\": 1, \"end_column\": 13, \"level\": \"error\", \"code\": \"syntax\", \
             \"message\": \"`&&` is `and`\", \"fix\": \"and\"}"
        );
        assert_eq!(finding.fixed(source).as_deref(), Some("let a = b and c\n"));
    }

    fn found(source: &str, start: usize, end: usize, fix: Option<&str>) -> Finding {
        let mut found = Found::syntax(Span::new(start, end), "something");
        found.fix = fix.map(str::to_owned);
        found.place(&Lines::new(source))
    }

    #[test]
    fn the_fixes_of_several_findings_are_put_in_at_once() {
        let source = "let a = b && !c || d\n";
        let findings = [
            found(source, 16, 18, Some("or")),
            found(source, 10, 12, Some("and")),
            found(source, 13, 14, Some("not ")),
            found(source, 4, 5, None),
        ];
        let all: Vec<&Finding> = findings.iter().collect();
        let (text, put_in) = Finding::fixed_all(source, &all);
        assert_eq!(text, "let a = b and not c or d\n");
        let starts: Vec<u32> = put_in.iter().map(|finding| finding.bytes.0).collect();
        assert_eq!(starts, [10, 13, 16]);
        assert_eq!(
            Finding::fixed_all(source, &[]),
            (source.to_owned(), Vec::new())
        );
    }

    #[test]
    fn a_fix_for_a_part_that_another_changed_is_left_out() {
        let source = "abcdef\n";
        // The second begins inside the first and is left out. The third begins where
        // the first ended and is put in, and the fourth begins where the third began.
        let findings = [
            found(source, 1, 4, Some("X")),
            found(source, 3, 5, Some("Y")),
            found(source, 4, 4, Some("-")),
            found(source, 4, 6, Some("Q")),
        ];
        let all: Vec<&Finding> = findings.iter().collect();
        let (text, put_in) = Finding::fixed_all(source, &all);
        assert_eq!(text, "aX-ef\n");
        assert_eq!(put_in.len(), 2);
        // A part that is not of the text is passed over, as one that splits a character.
        let source = "é\n";
        let findings = [
            found(source, 1, 2, Some("x")),
            found(source, 2, 9, Some("y")),
        ];
        let all: Vec<&Finding> = findings.iter().collect();
        assert_eq!(Finding::fixed_all(source, &all).0, source);
    }

    #[test]
    fn a_hundred_of_each_level_are_kept_and_what_is_taken_back_counts_no_more() {
        let error = || Found::syntax(Span::default(), "an error");
        let warning = || Found::warning(Code::RawEscape, Span::default(), "a warning");
        let mut kept = Kept::default();
        for _ in 0..MOST + 5 {
            kept.keep(warning());
            kept.keep(error());
        }
        assert_eq!(kept.len(), 2 * MOST);
        assert!(kept.full());
        // Five of each stay: there is room for ninety-five more of each.
        kept.truncate(10);
        assert!(!kept.full());
        for _ in 0..2 * MOST {
            kept.keep(error());
        }
        assert_eq!(kept.len(), MOST + 5);
        assert!(kept.full());
        for _ in 0..2 * MOST {
            kept.keep(warning());
        }
        assert_eq!(kept.len(), 2 * MOST);
        // An earlier reading's errors are counted.
        let mut kept = Kept::of(kept.in_order());
        assert!(kept.full());
        kept.truncate(2 * MOST + 1);
        kept.keep(error());
        assert_eq!(kept.len(), 2 * MOST);
    }
}

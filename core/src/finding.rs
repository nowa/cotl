//! What a reader says of a file: an error or a warning, as data.
//!
//! A finding is written for the person who reads it and for the agent that wrote the
//! file: where it stands, a code that stays the same, a message, a hint, and the text of
//! the fix where the fix is mechanical (RFC 0017, "The tool").

use std::fmt;

use crate::about::{About, By};
use crate::failure::{Failure, FailureCode};
use crate::json;
use crate::span::{Lines, Origin, Position, Span};
use std::fmt::Write as _;

/// How much a finding weighs: a file with an error is not loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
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

/// The word of the level, [`Level::as_str`].
impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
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
    /// An operation, or a step, is given a kind of value that it never takes, which is
    /// known when the file is read. While a file runs the same is the failure
    /// `wrong_kind`.
    BadKind,
    /// The event does not take this answer.
    BadAnswer,
    /// An example does not hold.
    BadExample,
    /// A `match` has no part for a value that there may be.
    MissingCase,
    /// A function, an action or a file reaches itself.
    Cycle,
    /// A text in double quotes holds a name in braces, and no `f` stands before it.
    PlainBraces,
    /// `??` after a fact that always has a value.
    NeverNone,
    /// A comparison with a written value that the other side never has, or of bytes with
    /// something else.
    NeverEqual,
    /// A field that a declared record does not have.
    NoField,
    /// A signature of `hash.hmac_sha256` in a plain comparison, which tells by its time how
    /// much of a guess is right.
    ComparedSignature,
    /// A parameter that is `none` where a use leaves it out, read first where `none`
    /// fails.
    MayBeNone,
    /// A text in single quotes that is nothing but `\n` and `\t`.
    RawEscape,
    /// A whole number that is written with a 0 before it, as `0755`: it is read in tens.
    LeadingZero,
    /// A `defer` that is the last step of its block.
    DeferLast,
    /// A `while` whose steps wait and use no action.
    Polling,
    /// A `stop` where an action has nothing to do, which ends what used the action too.
    StopsCaller,
    /// A rule with `held` whose `when` can only stay as it is.
    HeldFixed,
    /// A step that begins with a word of the language which is also an action of the file.
    StepWord,
    /// An answer or a fact with arguments of the place that has the name of a function of
    /// the language.
    HidesFunction,
    /// The record of an example gives a kept value or a parameter what an action that
    /// begins with its name gives.
    HidesAction,
    /// An example reads a fact that is a time and that it does not give: the time is the first
    /// one there is.
    FactNotGiven,
    /// A `let` or an `as` gives a name that is there already, outside of its block, and does not
    /// change that one: nothing reads the new name, or the condition of the `while` around it reads
    /// the old one for ever.
    Shadowed,
    /// A written text that is no address, where one is taken and the place names no hosts.
    BadUri,
    /// A field of `event` that no event of the rule has.
    EventField,
    /// An action that the host could not begin by its head.
    UnfitHead,
    /// A written command for a shell, with `-c` and then a text with values in it.
    ShellPlaceholder,
    /// The list of what the file may use would be longer than a list may be. The file
    /// itself has no error.
    Limit,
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
            Self::BadKind => "bad_kind",
            Self::BadAnswer => "bad_answer",
            Self::BadExample => "bad_example",
            Self::MissingCase => "missing_case",
            Self::Cycle => "cycle",
            Self::PlainBraces => "plain_braces",
            Self::NeverNone => "never_none",
            Self::NeverEqual => "never_equal",
            Self::NoField => "no_field",
            Self::ComparedSignature => "compared_signature",
            Self::MayBeNone => "may_be_none",
            Self::RawEscape => "raw_escape",
            Self::LeadingZero => "leading_zero",
            Self::DeferLast => "defer_last",
            Self::Polling => "polling",
            Self::StopsCaller => "stops_caller",
            Self::HeldFixed => "held_fixed",
            Self::StepWord => "step_word",
            Self::HidesFunction => "hides_function",
            Self::HidesAction => "hides_action",
            Self::FactNotGiven => "fact_not_given",
            Self::Shadowed => "shadowed",
            Self::BadUri => "bad_uri",
            Self::EventField => "event_field",
            Self::UnfitHead => "unfit_head",
            Self::ShellPlaceholder => "shell_placeholder",
            Self::Limit => "limit",
        }
    }
}

/// The code as it is printed, [`Code::as_str`].
impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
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
    pub(crate) about: Option<Box<About>>,
    pub(crate) failure: Option<Box<FailedWith>>,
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
            about: None,
            failure: None,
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
            about: None,
            failure: None,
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

    /// The parts of what the finding is about.
    pub(crate) fn about(mut self, about: About) -> Self {
        self.about = Some(Box::new(about));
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
            about: self.about,
            failure: self.failure,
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

    /// Takes back what was kept after there were `len`, to put it together with others.
    pub(crate) fn take_after(&mut self, len: usize) -> Vec<Found> {
        let taken = self.found.split_off(len.min(self.found.len()));
        self.errors -= taken
            .iter()
            .filter(|found| found.level == Level::Error)
            .count();
        taken
    }

    /// The finding that was kept last.
    pub(crate) fn last_mut(&mut self) -> Option<&mut Found> {
        self.found.last_mut()
    }

    /// What is kept.
    pub(crate) fn iter(&self) -> impl Iterator<Item = &Found> {
        self.found.iter()
    }

    /// What is kept, to say more in one of them. The level of none is changed.
    pub(crate) fn iter_mut(&mut self) -> impl Iterator<Item = &mut Found> {
        self.found.iter_mut()
    }

    /// Whether the file has its hundred errors: no further one is kept.
    pub(crate) fn full(&self) -> bool {
        self.errors >= MOST
    }

    pub(crate) fn has_error(&self) -> bool {
        self.errors > 0
    }

    /// Whether an error stands at a part of the text, on more of it or on less.
    pub(crate) fn has_error_at(&self, span: Span) -> bool {
        self.found.iter().any(|found| {
            found.level == Level::Error
                && found.span.start < span.end
                && span.start < found.span.end
        })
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
#[non_exhaustive]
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
    /// What it is about, in the parts that the message is made of, where it says
    /// something: for a host that says it in another language.
    pub about: Option<Box<About>>,
    /// The failure with which what was tried ended, where an example does not hold and that
    /// is why, or may be.
    pub failure: Option<Box<FailedWith>>,
}

/// The failure that a [`Finding`] tells of.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct FailedWith {
    /// Its code.
    pub code: FailureCode,
    /// What went wrong, for a person.
    pub message: String,
    /// Who gave it.
    pub by: By,
    /// The step of the run that failed with it. That of a value has none.
    pub at: Option<Origin>,
    /// What it is about, where the language made it and knows.
    pub about: Option<Box<About>>,
}

impl FailedWith {
    pub(crate) fn of(failure: &Failure) -> Box<Self> {
        Box::new(Self {
            code: failure.code.clone(),
            message: failure.message.clone(),
            by: failure.by,
            at: failure.at.clone(),
            about: failure.about.clone(),
        })
    }

    /// The object of JSON that says it, with the fields of the line `failure` of `cotl try`.
    fn write(&self, out: &mut String) {
        out.push_str("{\"code\": ");
        json::write_text(out, self.code.as_str());
        out.push_str(", \"message\": ");
        json::write_text(out, &self.message);
        let _ = write!(out, ", \"by\": \"{}\"", self.by);
        if let Some(about) = &self.about {
            let _ = write!(out, ", \"about\": {}", about.to_json());
        }
        if let Some(at) = &self.at {
            out.push_str(", \"file\": ");
            json::write_text(out, &at.file);
            let _ = write!(out, ", \"line\": {}", at.line);
        }
        out.push('}');
    }
}

/// The finding as one line without the name of its file: where it begins, its level,
/// its code and its message, as `3:7: error no_fact: nothing is named `sesion``. The
/// hint, the nearest names and the fix are not written.
impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.line(f, self.level.as_str())
    }
}

impl Finding {
    /// Whether the file is not loaded because of it.
    pub fn is_error(&self) -> bool {
        self.level == Level::Error
    }

    /// The line of the finding, with a word where its level stands.
    fn line(&self, f: &mut impl fmt::Write, word: &str) -> fmt::Result {
        write!(f, "{}: {word} {}: {}", self.start, self.code, self.message)
    }

    /// The line of a finding whose fix a tool put in: as the finding is written,
    /// with `fixed` where its level stands, as `3:7: fixed raw_escape: …`.
    pub(crate) fn fixed_line(&self) -> String {
        let mut line = String::new();
        let _ = self.line(&mut line, "fixed");
        line
    }

    /// The finding as one line of JSON, an object with `kind` as `finding`.
    pub fn to_json(&self, file: &str) -> String {
        self.json(file, false)
    }

    /// The line of JSON of a finding whose fix a tool put in: the object of
    /// [`Finding::to_json`], with `fixed` as `true` after its other fields.
    pub(crate) fn to_json_fixed(&self, file: &str) -> String {
        self.json(file, true)
    }

    fn json(&self, file: &str, fixed: bool) -> String {
        let mut out = String::from("{\"kind\": \"finding\", \"file\": ");
        json::write_text(&mut out, file);
        for (name, number) in [
            ("line", self.start.line),
            ("column", self.start.column),
            ("end_line", self.end.line),
            ("end_column", self.end.column),
        ] {
            let _ = write!(out, ", \"{name}\": {number}");
        }
        let text = |out: &mut String, name: &str, text: Option<&str>| {
            if let Some(text) = text {
                let _ = write!(out, ", \"{name}\": ");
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
        if let Some(about) = &self.about {
            let _ = write!(out, ", \"about\": {}", about.to_json());
        }
        if let Some(failure) = &self.failure {
            out.push_str(", \"failure\": ");
            failure.write(&mut out);
        }
        if fixed {
            out.push_str(", \"fixed\": true");
        }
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
    pub(crate) fn fixed_all<'f>(source: &str, findings: &[&'f Self]) -> (String, Vec<&'f Self>) {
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

    /// How many times [`Finding::fixed_through`] reads a text again after it put
    /// fixes in. A fix may show what stood behind an error, so one reading is not
    /// enough; and a fix that brought its own finding back would otherwise go on
    /// without end.
    pub(crate) const FIX_ROUNDS: usize = 8;

    /// The text with the fixes of its errors put in, through as many readings as
    /// that takes: the fixes of the errors that a reading finds are put in
    /// ([`Finding::fixed_all`]) and the text is read again, until a reading has no
    /// error with a fix, and [`Finding::FIX_ROUNDS`] times at most. `read` is the
    /// reading, which is the check of a text at its place, with the most bytes that a
    /// file of that place may have: the caller knows the place. The fix of a warning is
    /// not put in, and none of a reading is where the text would then be longer than
    /// its place takes: it would not be read.
    pub(crate) fn fixed_through(
        source: &str,
        mut read: impl FnMut(&str) -> (Vec<Self>, u64),
    ) -> Fixed {
        let mut text = source.to_owned();
        let (mut found, _) = read(&text);
        let mut put_in = Vec::new();
        for _ in 0..Self::FIX_ROUNDS {
            let errors: Vec<&Self> = found.iter().filter(|one| one.is_error()).collect();
            let (fixed, done) = Self::fixed_all(&text, &errors);
            if done.is_empty() {
                break;
            }
            let (after, most) = read(&fixed);
            if fixed.len() as u64 > most {
                break;
            }
            put_in.extend(done.into_iter().cloned());
            text = fixed;
            found = after;
        }
        Fixed {
            text,
            put_in,
            found,
        }
    }
}

/// A text with the fixes of its errors put in.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Fixed {
    /// The text after the last fix: the text that was given, where no fix was put in.
    pub text: String,
    /// The findings whose fixes were put in, in the order in which they were: those
    /// of a reading in the order of its text. Each has its place in the text that
    /// its reading read.
    pub put_in: Vec<Finding>,
    /// What the last reading found, in the text that is given back.
    pub found: Vec<Finding>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The most bytes of a file at the place of [`reading`].
    const LONGEST: usize = 1000;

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
        // A finding whose fix a tool put in says so after its other fields, and in
        // its line where its level stands.
        assert_eq!(
            finding.to_json_fixed("a.cotl"),
            "{\"kind\": \"finding\", \"file\": \"a.cotl\", \"line\": 1, \"column\": 11, \
             \"end_line\": 1, \"end_column\": 13, \"level\": \"error\", \"code\": \"syntax\", \
             \"message\": \"`&&` is `and`\", \"fix\": \"and\", \"fixed\": true}"
        );
        assert_eq!(finding.to_string(), "1:11: error syntax: `&&` is `and`");
        assert_eq!(finding.fixed_line(), "1:11: fixed syntax: `&&` is `and`");
        // So does one whose fix ends as an object does, and one without a fix.
        let braces = Found::syntax(Span::new(8, 9), "a record").fix("{}");
        let braces = braces.place(&Lines::new(source));
        assert!(
            braces
                .to_json_fixed("a.cotl")
                .ends_with("\"message\": \"a record\", \"fix\": \"{}\", \"fixed\": true}")
        );
        let plain = Found::syntax(Span::new(8, 9), "nothing to put in").place(&Lines::new(source));
        assert!(
            plain
                .to_json_fixed("a.cotl")
                .ends_with("\"message\": \"nothing to put in\", \"fixed\": true}")
        );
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

    /// A reading for the tests: each `from` in the text is an error whose fix is
    /// `to`, and each `!` is a warning whose fix takes it away. A file may have as many
    /// bytes as [`LONGEST`].
    fn reading(
        steps: &'static [(&'static str, &'static str)],
    ) -> impl FnMut(&str) -> (Vec<Finding>, u64) {
        move |text: &str| {
            let mut findings = Vec::new();
            for (from, to) in steps {
                for (at, _) in text.match_indices(from) {
                    findings.push(found(text, at, at + from.len(), Some(to)));
                }
            }
            for (at, _) in text.match_indices('!') {
                let warning = Found::warning(Code::Syntax, Span::new(at, at + 1), "something");
                findings.push(warning.fix("").place(&Lines::new(text)));
            }
            (findings, LONGEST as u64)
        }
    }

    #[test]
    fn the_fixes_of_a_text_are_put_in_until_a_reading_has_none() {
        // The fix of the first reading shows what the second finds, and so on: three
        // readings put fixes in, and the fourth finds the warning alone.
        let source = "a a!\n";
        let fixed = Finding::fixed_through(source, reading(&[("a", "b"), ("b", "c"), ("c", "d")]));
        assert_eq!(fixed.text, "d d!\n");
        let put_in: Vec<(u32, Option<&str>)> = fixed
            .put_in
            .iter()
            .map(|finding| (finding.bytes.0, finding.fix.as_deref()))
            .collect();
        assert_eq!(
            put_in,
            [
                (0, Some("b")),
                (2, Some("b")),
                (0, Some("c")),
                (2, Some("c")),
                (0, Some("d")),
                (2, Some("d")),
            ]
        );
        // The fix of a warning is not put in, and the warning is what is left.
        assert_eq!(fixed.found.len(), 1);
        assert!(!fixed.found[0].is_error());
        assert_eq!(fixed.found[0].bytes, (3, 4));
        // A text without an error with a fix is given back as it is, read once.
        let mut readings = 0;
        let fixed = Finding::fixed_through("x!\n", |text| {
            readings += 1;
            reading(&[("a", "b")])(text)
        });
        assert_eq!((fixed.text.as_str(), fixed.put_in.len()), ("x!\n", 0));
        assert_eq!((fixed.found.len(), readings), (1, 1));
    }

    #[test]
    fn a_fix_that_brings_its_finding_back_is_put_in_a_bounded_number_of_times() {
        let mut readings = 0;
        let fixed = Finding::fixed_through("a\n", |text| {
            readings += 1;
            reading(&[("a", "aa")])(text)
        });
        // Every reading doubles each `a`: one, and one more for each time that fixes
        // were put in.
        assert_eq!(readings, Finding::FIX_ROUNDS + 1);
        assert_eq!(
            fixed.text,
            format!("{}\n", "a".repeat(1 << Finding::FIX_ROUNDS))
        );
        assert_eq!(fixed.put_in.len(), (1 << Finding::FIX_ROUNDS) - 1);
        // What the last reading found is of the text that is given back.
        assert_eq!(fixed.found.len(), 1 << Finding::FIX_ROUNDS);
    }

    #[test]
    fn no_fix_makes_a_text_longer_than_its_place_takes() {
        let text = |length: usize| format!("a{}\n", " ".repeat(length - 2));
        // The fix makes the text one byte longer: up to the limit, and past it.
        let source = text(LONGEST - 1);
        let fixed = Finding::fixed_through(&source, reading(&[("a", "bb")]));
        assert_eq!((fixed.text.len(), fixed.put_in.len()), (LONGEST, 1));
        assert_eq!(fixed.found.len(), 0);
        let source = text(LONGEST);
        let fixed = Finding::fixed_through(&source, reading(&[("a", "bb")]));
        assert_eq!((fixed.text == source, fixed.put_in.len()), (true, 0));
        // The finding is still told, with its fix.
        assert_eq!(fixed.found.len(), 1);
        assert_eq!(fixed.found[0].fix.as_deref(), Some("bb"));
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

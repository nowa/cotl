//! The line by which a file says its place (RFC 0017, "The language: a file that says
//! its place").
//!
//! A reader needs the line before it reads the file, since the line says at which place
//! the file is read. So it is found by where it stands alone: it is the first line that
//! is neither empty nor a comment, and nothing more of the file is read for it. The
//! reader of the whole file holds the line to that same place, so the two never differ
//! on a file without an error: a `place` that stands lower, or that shares its line, is
//! `syntax` there, and is no line here.

use crate::CHECKS;
use crate::finding::{Code, Finding, Found, Level};
use crate::parse;
use crate::span::{Lines, Position, Span};
use crate::tree::{ItemKind, PlaceOf};

/// What the line of a file says.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Said {
    /// The place: by its name, or by the path of its file.
    pub place: SaidPlace,
    /// The paths of the files of packs, as they are written.
    pub packs: Vec<Part>,
    /// The name of the events that the lines of a source are.
    pub lines: Option<Part>,
    /// The line as a whole.
    pub line: Part,
}

/// The place that a line names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaidPlace {
    /// A place that the reader has by this name.
    Name(Part),
    /// The file of a place, by a path from the folder of the file that writes it.
    File(Part),
}

impl SaidPlace {
    /// The part of the line that names the place.
    pub fn part(&self) -> &Part {
        match self {
            Self::Name(part) | Self::File(part) => part,
        }
    }
}

/// A part of the line: what is written there, and where it stands.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Part {
    /// The name, or the text without its quotes.
    pub text: String,
    start: Position,
    end: Position,
    bytes: (u32, u32),
}

impl Part {
    fn new(text: &str, span: Span, lines: &Lines<'_>) -> Self {
        Self {
            text: text.to_owned(),
            start: lines.position(span.start),
            end: lines.position(span.end),
            bytes: (span.start, span.end),
        }
    }

    /// An error of the file that stands at this part: what a reader finds where the
    /// line and the reader do not say the same, or where the line names what the
    /// reader cannot take.
    pub fn error(&self, code: Code, message: impl Into<String>) -> Finding {
        let mut finding = Found::error(code, Span::default(), message).place(&Lines::new(""));
        finding.start = self.start;
        finding.end = self.end;
        finding.bytes = self.bytes;
        finding
    }
}

/// The line by which a file says its place, where the file has one.
///
/// A line that is not of the grammar is none: the reader of the file tells of it. In a
/// build that checks itself, the line is held against the reader of the whole text, as
/// [`said_checked`] does it.
pub fn said(source: &str) -> Option<Said> {
    if CHECKS {
        said_checked(source)
    } else {
        by_head(source)
    }
}

/// Finds the line as [`said`] does, and checks itself in any build: the text is read
/// whole as well, and where it has no error, it has the line for the one reader where
/// it has it for the other, at the same bytes. A difference between the two ends the
/// program.
pub fn said_checked(source: &str) -> Option<Said> {
    let said = by_head(source);
    let whole = parse::parse(source, usize::MAX);
    if whole
        .findings
        .iter()
        .all(|found| found.level != Level::Error)
    {
        let of_head = said.as_ref().map(|said| said.line.bytes);
        let of_whole = whole
            .file
            .items
            .iter()
            .find(|item| matches!(item.kind, ItemKind::Place(_)))
            .map(|item| (item.span.start, item.span.end));
        assert_eq!(
            of_head, of_whole,
            "the line of a place, by the head of the text and by the text"
        );
    }
    said
}

/// The line, by the head of the text alone.
fn by_head(source: &str) -> Option<Said> {
    let head = head(source)?;
    // The comments above the line are read with it, so that every offset is one of
    // the file. The line is one line, whatever limit a place sets for a file.
    let parsed = parse::parse(head, usize::MAX);
    if !parsed.findings.is_empty() {
        return None;
    }
    let [item] = parsed.file.items.as_slice() else {
        return None;
    };
    let ItemKind::Place(line) = &item.kind else {
        return None;
    };
    let lines = Lines::new(head);
    let place = match &line.place {
        PlaceOf::Name(word) => SaidPlace::Name(Part::new(&word.text, word.span, &lines)),
        PlaceOf::File(path, span) => SaidPlace::File(Part::new(path, *span, &lines)),
    };
    Some(Said {
        place,
        packs: line
            .packs
            .iter()
            .map(|(path, span)| Part::new(path, *span, &lines))
            .collect(),
        lines: line
            .lines
            .as_ref()
            .map(|name| Part::new(&name.text(), name.span(), &lines)),
        line: Part::new(item.span.of(head), item.span, &lines),
    })
}

/// The text up to the end of the first line that is neither empty nor a comment, where
/// that line begins with the word `place`. The end of the line is a part of it: a
/// carriage return before the line feed is not alone there.
fn head(source: &str) -> Option<&str> {
    let bytes = source.as_bytes();
    let mut at = if source.starts_with('\u{feff}') {
        '\u{feff}'.len_utf8()
    } else {
        0
    };
    loop {
        match bytes.get(at)? {
            b' ' | b'\t' | b'\r' | b'\n' => at += 1,
            b'#' => {
                while bytes.get(at).is_some_and(|&b| b != b'\n') {
                    at += 1;
                }
            }
            _ => break,
        }
    }
    let rest = &source[at..];
    let after = rest.strip_prefix("place")?;
    if after
        .bytes()
        .next()
        .is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return None;
    }
    let end = rest.find('\n').map_or(source.len(), |end| at + end + 1);
    Some(&source[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether the reader of the whole file finds the line, and finds no error.
    fn read_whole(source: &str) -> (bool, bool) {
        let parsed = parse::parse(source, usize::MAX);
        let has = parsed
            .file
            .items
            .iter()
            .any(|item| matches!(item.kind, ItemKind::Place(_)));
        let fine = parsed
            .findings
            .iter()
            .all(|found| found.level != Level::Error);
        (has, fine)
    }

    #[test]
    fn the_line_says_a_place_its_packs_and_its_lines() {
        let said = said("place run\n").expect("a line");
        assert!(matches!(&said.place, SaidPlace::Name(part) if part.text == "run"));
        assert!(said.packs.is_empty() && said.lines.is_none());
        assert_eq!(said.line.text, "place run");

        let source = "#!/usr/bin/env cotl\n# A day.\n\n  place serve pack \"day.json\" pack 'more.json' lines log.line\non job => 1\n";
        let said = super::said(source).expect("a line");
        assert!(matches!(&said.place, SaidPlace::Name(part) if part.text == "serve"));
        let packs: Vec<&str> = said.packs.iter().map(|part| &*part.text).collect();
        assert_eq!(packs, ["day.json", "more.json"]);
        assert_eq!(
            said.lines.as_ref().map(|part| &*part.text),
            Some("log.line")
        );
        // Each part stands where the file has it.
        let finding = said.packs[0].error(Code::NotHere, "another pack");
        assert_eq!((finding.start.line, finding.start.column), (4, 20));
        assert_eq!((finding.end.line, finding.end.column), (4, 30));
        let (start, end) = (finding.bytes.0 as usize, finding.bytes.1 as usize);
        assert_eq!(&source[start..end], "\"day.json\"");
        assert!(finding.is_error() && finding.code == Code::NotHere);

        let said = super::said("\u{feff}place \"places/guard.json\"").expect("a line");
        assert!(matches!(&said.place, SaidPlace::File(part) if part.text == "places/guard.json"));
    }

    #[test]
    fn a_file_without_the_line_says_nothing() {
        for source in [
            "",
            "# place run\n",
            "action main() {\n}\n",
            "let place = 1\n",
            "places run\n",
            "place_of run\n",
            "use \"a.cotl\" as a\nplace run\n",
        ] {
            assert_eq!(said(source), None, "{source:?}");
        }
    }

    /// The reader of the head and the reader of the file agree: a file without an
    /// error has the line for the one where it has it for the other, and a line that
    /// only one of them would take is an error of the file.
    #[test]
    fn the_head_and_the_file_are_read_alike() {
        let fine = [
            "place run\n",
            "place run",
            "place serve lines job\naction a() {\n}\n",
            "\n\n# c\nplace \"p.json\" pack \"a.json\"\nuse \"l.cotl\" as l\n",
            "place run\r\nlet a = 1\r\n",
            "\tplace run # the place\nlet a = 1\n",
            "let a = 1\n",
            "# only a comment\n",
        ];
        for source in fine {
            let (has, fine) = read_whole(source);
            assert!(fine, "{source:?}");
            assert_eq!(said(source).is_some(), has, "{source:?}");
        }
        // Each of these has a `place` that the head does not take: the file has an
        // error, so nothing loads it at the place where it would then be read.
        let wrong = [
            "place\n",
            "place run; let a = 1\n",
            "; place run\n",
            "let a = 1\nplace run\n",
            "place run pack\n",
            "place run pack \"a.json\" pack\n",
            "place run lines\n",
            "place \"a\nb.json\"\n",
            "place run extra\n",
            "place run pack 1\n",
            "place f\"p.json\"\n",
            "place 1\n",
            "place serve lines \"job\"\n",
            "place\nrun\n",
            "place run pack\n\"a.json\"\n",
        ];
        for source in wrong {
            let (_, fine) = read_whole(source);
            assert!(!fine, "{source:?}");
            assert_eq!(said(source), None, "{source:?}");
        }
        // And in these the head has its line, and what stands below it is the error.
        for source in ["place run\nplace serve\n", "place run\nlines job\n"] {
            let (_, fine) = read_whole(source);
            assert!(!fine, "{source:?}");
            assert!(said(source).is_some(), "{source:?}");
        }
    }
}

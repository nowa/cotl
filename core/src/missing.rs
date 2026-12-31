//! The parts that a `match` has not, begun where they belong: an editor puts them there when a
//! person asks for it, who then says what is done in each.

use crate::finding::Finding;
use crate::token;

/// What to write into a text, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingParts {
    /// The byte before which it stands.
    pub at: usize,
    /// The parts, each without its value, or with an empty block.
    pub text: String,
}

/// The parts that are missing by a finding of this text, behind the last one that is there:
/// each on a line of its own where the bracket that closes has one, and on the line of the
/// `match` otherwise. A part that is a value ends with its `=>`, which is no whole file: what
/// stands behind it is for the person to say.
pub fn missing_parts(source: &str, finding: &Finding) -> Option<MissingParts> {
    let about = finding.about.as_ref()?;
    if about.lacks().is_empty() {
        return None;
    }
    let then = if about.is_among_steps() {
        " { }"
    } else {
        " =>"
    };
    let parts = about.lacks().iter().map(|one| format!("{one}{then}"));
    let open = brace(source, finding.bytes.1 as usize)?;
    let close = open + 1 + token::closes(source.get(open + 1..)?)?;
    let line = source[..close].rfind('\n').map_or(0, |end| end + 1);
    let before = &source[line..close];
    if before.trim_start().is_empty() {
        let end = if source[..line].ends_with("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let text = parts.map(|part| format!("{before}  {part}{end}")).collect();
        return Some(MissingParts { at: line, text });
    }
    let at = source[..close].trim_end().len();
    let parts: Vec<String> = parts.collect();
    let first = match source.as_bytes()[at - 1] {
        b'{' | b';' => " ",
        _ => "; ",
    };
    let last = if at == close { " " } else { "" };
    let text = format!("{first}{}{last}", parts.join("; "));
    Some(MissingParts { at, text })
}

/// The `{` behind the value of a `match`, which ends at this byte.
fn brace(source: &str, end: usize) -> Option<usize> {
    let mut at = end;
    loop {
        let rest = source.get(at..)?;
        let next = rest.trim_start();
        at += rest.len() - next.len();
        match next.as_bytes().first()? {
            b'{' => return Some(at),
            b'#' => at += next.find('\n')?,
            _ => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Files, Host, Pack, Place, UseError, Used, check_file};

    struct NoFiles;

    impl Files for NoFiles {
        fn used(&mut self, _: &str, _: &str) -> Result<Used, UseError> {
            Err("there is none".into())
        }
    }

    /// A text with the parts that it lacks in it, as an editor puts them there.
    fn begun(source: &str) -> Option<String> {
        let place = r#"{"place": "run", "level": 3, "packs": ["io"]}"#;
        let pack = r#"{"pack": "io", "version": 1, "actions": []}"#;
        let packs = vec![Pack::from_json(pack).expect("the pack")];
        let host = Host::new(Place::from_json(place).expect("the place"), packs);
        let found = check_file("a.cotl", source, &host.expect("the host"), &mut NoFiles);
        let mut all = found.iter().filter_map(|one| missing_parts(source, one));
        let missing = all.next()?;
        assert_eq!(all.next(), None, "{source}");
        let (before, after) = source.split_at(missing.at);
        Some(format!("{before}{}{after}", missing.text))
    }

    #[test]
    fn the_missing_parts_stand_behind_those_that_are_there() {
        let records = "record a { kind: \"a\" }\nrecord b { kind: \"b\" }\nrecord c { kind: \"c\" }\nrecord every = a | b | c\n";
        let rows = [
            (
                "fn f(x: every) = match x { a => 1; b => 2 }",
                "fn f(x: every) = match x { a => 1; b => 2; c => }",
            ),
            (
                "fn f(x: every) = match x { a => 1; b => 2; }",
                "fn f(x: every) = match x { a => 1; b => 2; c => }",
            ),
            (
                "fn f(x: every) = match x {a => 1}",
                "fn f(x: every) = match x {a => 1; b =>; c => }",
            ),
            (
                "fn f(x: every) = match x { }",
                "fn f(x: every) = match x { a =>; b =>; c => }",
            ),
            (
                "fn f(x: every) = match x {}",
                "fn f(x: every) = match x { a =>; b =>; c => }",
            ),
            (
                "fn f(x: every) = [match x {\n  a => 1\n}]",
                "fn f(x: every) = [match x {\n  a => 1\n  b =>\n  c =>\n}]",
            ),
            (
                "action f(x: every) {\n  match x {\n    a { stop }\n  }\n}",
                "action f(x: every) {\n  match x {\n    a { stop }\n    b { }\n    c { }\n  }\n}",
            ),
            (
                "action f(x: every) { match x { a pass } }",
                "action f(x: every) { match x { a pass; b { }; c { } } }",
            ),
            (
                "fn f(x: \"}\" | \"b\" = none) = match x { \"}\" => 1 }",
                "fn f(x: \"}\" | \"b\" = none) = match x { \"}\" => 1; \"b\" =>; none => }",
            ),
        ];
        for (source, wanted) in rows {
            let begun = begun(&format!("{records}{source}\n"));
            assert_eq!(begun, Some(format!("{records}{wanted}\n")), "{source}");
            // With the ends of lines of another system.
            let [source, wanted] = [source, wanted].map(|text| text.replace('\n', "\r\n"));
            let records = records.replace('\n', "\r\n");
            let begun = self::begun(&format!("{records}{source}\r\n"));
            assert_eq!(begun, Some(format!("{records}{wanted}\r\n")), "{source}");
        }
        // Where it may be anything, only an `else` helps, and what that does is not known.
        assert_eq!(begun("fn f(x: int) = match x { 1 => 1 }\n"), None);
        // Another finding that has a bracket behind it lacks no part.
        let other = "fn f(x: every) = match x.d { 1 => 1; else => 2 }\n";
        assert_eq!(begun(&format!("{records}{other}")), None);
    }
}

//! A word of the language that a file takes for a name: each place of it is told, with
//! one name for all of them as the fix.

use super::NEVER;
use crate::finding::{Found, Kept};
use crate::span::Span;
use crate::token::{Kind, Mark, Token};

/// Where the grammar met a word that is never a name and wanted a name or a value.
#[derive(Clone, Copy, Debug)]
pub(super) struct Met {
    pub(super) span: Span,
    /// Whether the word is given to something there, as in `let starts = 3`.
    pub(super) names: bool,
}

/// The words that may begin a value, or are one. Where a file has one of them for a name,
/// nobody can tell which of its places mean the name: `fn f(none) = none` reads as a
/// function that gives nothing, and with another name for the parameter alone it would be
/// one, without a word. So these are told, and get no other name.
const BEGIN: [&str; 5] = ["if", "not", "true", "false", "none"];

/// Gives the findings of the words that the file has as names the name that would do, and
/// adds those of the places that the grammar did not come to. A word that the file gives
/// to nothing is left as it was told: `if starts "http"` lacks its value, and no other
/// name mends it.
///
/// The two tokens beside a word tell whether it is a name: the grammar leaves a step at the
/// first error, and what is behind it in the same one is told by them.
pub(super) fn told(source: &str, tokens: &[Token], met: &[Met], findings: &mut Kept) {
    // What was read a second time as something else has no finding any more.
    let is_told = |met: &&Met| findings.iter().any(|found| found.span == met.span);
    let met: Vec<Met> = met.iter().filter(is_told).copied().collect();
    let mut words: Vec<&str> = Vec::new();
    for at in met.iter().filter(|met| met.names) {
        let word = at.span.of(source);
        if !words.contains(&word) && !BEGIN.contains(&word) {
            words.push(word);
        }
    }
    for word in words {
        let mut name = format!("{word}_");
        while tokens
            .iter()
            .any(|token| token.kind == Kind::Word && token.span.of(source) == name)
        {
            name.push('_');
        }
        let mut before = None;
        for (at, token) in tokens.iter().enumerate() {
            let is_word = token.kind == Kind::Word && token.span.of(source) == word;
            let is_name = is_word
                && (met.iter().any(|met| met.span == token.span)
                    || stands_alone(word, before, tokens.get(at + 1)));
            before = Some(Before {
                kind: token.kind,
                is_not: token.kind == Kind::Word && token.span.of(source) == "not",
                ends_a_value: is_name || ends_a_value(token, source),
            });
            if !is_name {
                continue;
            }
            let message = format!("`{word}` is a word of the language, and cannot be a name");
            let told = findings.iter_mut().find(|found| found.span == token.span);
            if let Some(found) = told {
                if !found.message.contains(" cannot be ") {
                    found.message = message;
                }
                found.fix = Some(name.clone());
                continue;
            }
            findings.keep(Found::syntax(token.span, message).fix(name.as_str()));
        }
    }
}

/// The token before a word.
struct Before {
    kind: Kind,
    /// Whether it is `not`, which `in` goes on.
    is_not: bool,
    ends_a_value: bool,
}

/// Whether a word that stands behind a value and before another one lacks one of the two, so
/// that it is itself the value. A field has any name, after its dot and before its colon.
fn stands_alone(word: &str, before: Option<Before>, after: Option<&Token>) -> bool {
    let after = after.map(|after| after.kind);
    let Some(before) = before else {
        return false;
    };
    if before.kind == Kind::Mark(Mark::Dot) || after == Some(Kind::Mark(Mark::Colon)) {
        return false;
    }
    let lacks_the_next = match after {
        Some(Kind::Mark(mark)) => !matches!(
            mark,
            Mark::RoundOpen | Mark::SquareOpen | Mark::CurlyOpen | Mark::Minus
        ),
        Some(Kind::ValueClose | Kind::End) | None => true,
        _ => false,
    };
    // `let` and `for` begin a step and what a bracket holds, and stand behind no value.
    lacks_the_next
        || !before.ends_a_value
            && !matches!(word, "let" | "for")
            && !(word == "in" && before.is_not)
}

/// Whether a value may end with a token.
fn ends_a_value(token: &Token, source: &str) -> bool {
    match token.kind {
        Kind::Word => {
            let word = token.span.of(source);
            !NEVER.contains(&word) || matches!(word, "true" | "false" | "none")
        }
        Kind::Int
        | Kind::Num
        | Kind::Duration
        | Kind::Text(_)
        | Kind::Bytes(_)
        | Kind::Pattern(_)
        | Kind::TextClose => true,
        Kind::Mark(mark) => matches!(
            mark,
            Mark::RoundClose | Mark::SquareClose | Mark::CurlyClose
        ),
        Kind::TextOpen | Kind::TextPiece(_) | Kind::ValueOpen(_) | Kind::ValueClose | Kind::End => {
            false
        }
    }
}

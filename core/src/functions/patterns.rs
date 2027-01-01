//! What is done with a pattern: `a matches re"…"`, `re.find`, `re.all`, `re.places` and
//! `re.replace`.
//!
//! A pattern is no value, so these are not in the table by which the other functions
//! are run: what runs a file holds each pattern that the file writes, read once, and
//! hands it over here.

use std::rc::Rc;

use super::texts::{just_so_many, places};
use crate::failure::{Failure, FailureCode, Fallible, Work};
use crate::ops;
use crate::pattern::{Found, Pattern};
use crate::time::Zone;
use crate::value::{List, Names, Record, Text, Value};

fn text_of<'a>(value: &'a Value, what: &str) -> Fallible<&'a Text> {
    match value {
        Value::Text(text) => Ok(text),
        other => Err(crate::failure::wrong_kind(
            &[other],
            format!(
                "{what} takes a text, and this is {}",
                other.kind().with_article()
            ),
        )),
    }
}

/// `a matches re"…"`: whether the pattern is found anywhere in the text.
pub fn matches(text: &Value, pattern: &Pattern, work: &mut Work) -> Fallible<bool> {
    pattern.found(text_of(text, "`matches`")?.as_str(), work)
}

/// A match as a value: `{text, groups}`, with `none` for a group that took no part, and
/// behind them what `more` holds.
fn match_value<const N: usize>(
    found: &Found,
    text: &str,
    pattern: &Pattern,
    (names, more): (&Rc<Names>, [Value; N]),
    work: &mut Work,
) -> Fallible<Value> {
    work.make_text(found.end - found.start)?;
    work.make_list(pattern.groups())?;
    let mut groups = Vec::with_capacity(pattern.groups());
    for number in 1..=pattern.groups() {
        groups.push(match found.group(text, number) {
            Some(group) => {
                work.through_text(group.len())?;
                Value::text(group)
            }
            None => Value::None,
        });
    }
    let mut values = Vec::with_capacity(2 + N);
    values.push(Value::text(&text[found.start..found.end]));
    values.push(Value::list(groups));
    values.extend(more);
    Ok(Value::Record(Record::of_names(names.clone(), values)))
}

/// The names of a match, which all matches of one use hold together.
fn names() -> Rc<Names> {
    Names::of(["text", "groups"].map(Text::from))
}

/// `re.find(t, pattern)`: `{text, groups}` of the first match. It fails without one.
pub fn find(text: &Value, pattern: &Pattern, work: &mut Work) -> Fallible<Value> {
    let text = text_of(text, "`re.find`")?.as_str();
    match pattern.first_in(text, work)? {
        Some(found) => match_value(&found, text, pattern, (&names(), []), work),
        None => Err(Failure::by_language(
            FailureCode::NotThere,
            "`re.find`: the pattern is not found in the text",
        )),
    }
}

/// The matches of a pattern in a text, found once and kept in their order. `re.all`
/// gives them as values, and `re.replace` with a function gives each of them to the
/// function and then puts what the function gave where the match stood: the text is
/// gone through once for both.
#[derive(Debug)]
pub struct Matches(Vec<Found>);

impl Matches {
    /// Every match of the pattern in the text.
    pub fn of(text: &Value, pattern: &Pattern, work: &mut Work) -> Fallible<Self> {
        let text = text_of(text, "a pattern")?.as_str();
        pattern.all_in(text, true, work).map(Self)
    }

    /// Every match that `re.replace` replaces: as many as `exactly` says, where it is no
    /// `none`.
    pub fn to_replace(
        text: &Value,
        pattern: &Pattern,
        exactly: &Value,
        work: &mut Work,
    ) -> Fallible<Self> {
        text_of(text, "`re.replace`")?;
        let exactly = places_of(exactly)?;
        let matches = Self::of(text, pattern, work)?;
        just_so_many(matches.0.len(), exactly, OF_THE_PATTERN)?;
        Ok(matches)
    }

    /// The matches as a list of `{text, groups}`. The text and the pattern are those
    /// that the matches were found with.
    pub fn values(&self, text: &Value, pattern: &Pattern, work: &mut Work) -> Fallible<Value> {
        let text = text_of(text, "a pattern")?.as_str();
        let names = names();
        let mut all = Vec::with_capacity(self.0.len());
        for found in &self.0 {
            all.push(match_value(found, text, pattern, (&names, []), work)?);
        }
        Ok(Value::list(all))
    }
}

/// `re.all(t, pattern)`: `{text, groups}` of every match, one after another.
pub fn all(text: &Value, pattern: &Pattern, work: &mut Work) -> Fallible<Value> {
    Matches::of(text, pattern, work)?.values(text, pattern, work)
}

/// `re.places(t, pattern)`: `{text, groups, from, to}` of every match, one after another.
/// The places are counted in characters. The matches stand in their order, so the text is
/// gone through once for all of them.
pub fn all_with_places(text: &Value, pattern: &Pattern, work: &mut Work) -> Fallible<Value> {
    let matches = Matches::of(text, pattern, work)?;
    let text = text_of(text, "a pattern")?.as_str();
    work.through_text(text.len())?;
    let names = Names::of(["text", "groups", "from", "to"].map(Text::from));
    // A byte of the text, and how many characters stand before it.
    let (mut byte, mut number) = (0, 0);
    let mut number_of = |to: usize| {
        number += text[byte..to].chars().count();
        byte = to;
        Value::Int(number as i64)
    };
    let mut all = Vec::with_capacity(matches.0.len());
    for found in &matches.0 {
        let places = [number_of(found.start), number_of(found.end)];
        all.push(match_value(found, text, pattern, (&names, places), work)?);
    }
    Ok(Value::list(all))
}

/// The text with each match replaced by what `new` gives for it.
fn replaced(
    text: &str,
    matches: &[Found],
    work: &mut Work,
    mut new: impl FnMut(usize, &mut String) -> Fallible<()>,
) -> Fallible<Value> {
    let mut made = String::new();
    let mut at = 0;
    for (number, found) in matches.iter().enumerate() {
        // A match of another text may stand where this text has no character.
        let (Some(before), true) = (text.get(at..found.start), text.is_char_boundary(found.end))
        else {
            return Err(Failure::by_language(
                FailureCode::WrongKind,
                "`re.replace`: the matches are of another text",
            ));
        };
        made.push_str(before);
        new(number, &mut made)?;
        work.text_fits(made.len())?;
        at = found.end;
    }
    made.push_str(&text[at..]);
    work.make_text(made.len())?;
    Ok(Value::text(made))
}

/// What is told where the matches are not as many as they must be.
const OF_THE_PATTERN: &str = "`re.replace`: the pattern";

/// The `exactly` of `re.replace`: a whole number, or `none`.
fn places_of(exactly: &Value) -> Fallible<Option<u64>> {
    let exactly = match exactly {
        Value::None => None,
        Value::Int(exactly) => Some(*exactly),
        other => {
            return Err(crate::failure::wrong_kind(
                &[other],
                format!(
                    "`re.replace` takes an int as `exactly`, and this is {}",
                    other.kind().with_article()
                ),
            ));
        }
    };
    places(exactly, "`re.replace`")
}

/// `re.replace(t, pattern, new, exactly?)` with a text: the text with every match replaced
/// by it, as it is. What a group took is put in with a function: `m => m.groups[0]`.
/// `exactly` is `none` where it is not given.
pub fn replace(
    text: &Value,
    pattern: &Pattern,
    new: &Value,
    exactly: &Value,
    work: &mut Work,
) -> Fallible<Value> {
    let text = text_of(text, "`re.replace`")?.as_str();
    let Value::Text(new) = new else {
        return Err(crate::failure::wrong_kind(
            &[new],
            format!(
                "`re.replace` takes a text or a function as `new`, and this is {}",
                new.kind().with_article()
            ),
        ));
    };
    let exactly = places_of(exactly)?;
    let matches = pattern.all_in(text, false, work)?;
    just_so_many(matches.len(), exactly, OF_THE_PATTERN)?;
    replaced(text, &matches, work, |_, made| {
        made.push_str(new.as_str());
        Ok(())
    })
}

/// `re.replace(t, pattern, m => VALUE)`: the text with every match replaced by what the
/// function gave for it, written as `text` writes it. `new` holds that for each match,
/// in their order: what runs a file finds the matches, computes `new` from their
/// values, and hands both over here.
pub fn replace_each(
    text: &Value,
    matches: &Matches,
    new: &List,
    zone: &dyn Zone,
    work: &mut Work,
) -> Fallible<Value> {
    let text = text_of(text, "`re.replace`")?.as_str();
    if new.len() != matches.0.len() {
        return Err(Failure::by_language(
            FailureCode::WrongKind,
            "`re.replace`: there is not one text for each match",
        ));
    }
    replaced(text, &matches.0, work, |number, made| {
        ops::show(&new.as_slice()[number], zone, made)
    })
}

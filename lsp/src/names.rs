//! The names that a file gives: where a name is given, where it is used, and whether
//! a text reads as before once a name is written in another way (RFC 0020, "Where a
//! name is given").
//!
//! Nothing here reaches a file. The server hands over each text with its marks.

use crate::tables::HashMap;
use std::cell::OnceCell;
use std::rc::Rc;

use cotl_core::tools::{GivenAt, Item, Mark, Marks, What};
use cotl_core::{Finding, Host};

/// A text that is looked through for names: a document, or a file of the disk.
#[derive(Debug)]
pub(crate) struct Text {
    /// The name under which the reader knows it.
    pub(crate) name: String,
    pub(crate) uri: String,
    pub(crate) text: String,
    /// The host at whose place its marks are found.
    pub(crate) host: Rc<Host>,
}

impl Text {
    /// What the text writes at some of its bytes.
    pub(crate) fn written(&self, bytes: (u32, u32)) -> &str {
        let written = self.text.get(bytes.0 as usize..bytes.1 as usize);
        written.unwrap_or_default()
    }
}

/// A text with its marks. The marks of a text are several times the text: a text is
/// held with them only while they are looked through.
#[derive(Debug)]
pub(crate) struct Looked {
    pub(crate) of: Rc<Text>,
    pub(crate) marks: Marks,
    /// The items that give a name, by their numbers, in the order of their names:
    /// made when a name is first asked for.
    by_name: OnceCell<Vec<u32>>,
}

impl std::ops::Deref for Looked {
    type Target = Text;

    fn deref(&self) -> &Text {
        &self.of
    }
}

impl Looked {
    /// A text with the marks that it has at the place of its host.
    pub(crate) fn marked(of: Text) -> Self {
        Self::marked_of(Rc::new(of))
    }

    /// The same, of a text that is held.
    pub(crate) fn marked_of(of: Rc<Text>) -> Self {
        let marks = cotl_core::tools::marks(&of.text, &of.host);
        Self::with(of, marks)
    }

    /// A text with marks that were found before.
    pub(crate) fn with(of: Rc<Text>, marks: Marks) -> Self {
        let by_name = OnceCell::new();
        Self { of, marks, by_name }
    }

    /// The first item of the file that gives a name as a function, an action or
    /// whatever `what` says. A file may give a hundred thousand names, and a text
    /// that uses it may name each: the items are looked through once, and not once
    /// for each name.
    fn item(&self, what: What, name: &str) -> Option<&Item> {
        let items = &self.marks.items;
        let name_of = |number: &u32| {
            let named = items[*number as usize].name.as_ref();
            named.map_or("", |(_, name)| name.as_str())
        };
        let by_name = self.by_name.get_or_init(|| {
            let gives = |number: &u32| items[*number as usize].name.is_some();
            let mut numbers: Vec<u32> = (0..items.len() as u32).filter(gives).collect();
            // Those of one name stay in the order of the text.
            numbers.sort_by_key(|number| name_of(number));
            numbers
        });
        let from = by_name.partition_point(|number| name_of(number) < name);
        let of_name = by_name[from..].iter();
        let of_name = of_name.take_while(|number| name_of(number) == name);
        let is = |item: &&Item| matches!(&item.name, Some((of, _)) if *of == what);
        of_name.map(|number| &items[*number as usize]).find(is)
    }

    /// The mark that begins at a byte.
    pub(crate) fn mark_from(&self, at: u32) -> Option<&Mark> {
        let marks = &self.marks.marks;
        let found = marks.binary_search_by_key(&at, |mark| mark.bytes.0).ok()?;
        marks.get(found)
    }

    /// The path of the `use` that gives the name for a file at a byte.
    pub(crate) fn used_at(&self, at: u32) -> Option<&str> {
        let gives = |item: &&Item| item.named.is_some_and(|named| named.0 == at);
        let item = self.marks.items.iter().find(gives)?;
        item.path.as_ref().map(|(path, _)| path.as_str())
    }

    /// The path of the `use` whose text holds a byte.
    pub(crate) fn path_at(&self, offset: usize) -> Option<&str> {
        self.marks.items.iter().find_map(|item| {
            let (path, (start, end)) = item.path.as_ref()?;
            (*start as usize <= offset && offset <= *end as usize).then_some(path.as_str())
        })
    }
}

/// The item of a file that gives a name to a file that uses it: the first of that
/// name, and none where the name begins with `_`, which is the file's own.
fn taken<'a>(file: &'a Looked, what: What, name: &str) -> Option<&'a Item> {
    if name.starts_with('_') {
        return None;
    }
    // A declared record gives its name as a function does, and is named as a type too.
    let what = match what {
        What::Type => What::Function,
        what => what,
    };
    file.item(what, name)
}

/// The byte at which a file gives what a mark of a file that uses it names: an item
/// of the file, or a parameter of the head of one.
pub(crate) fn given_in(file: &Looked, from: &Looked, mark: &Mark) -> Option<u32> {
    match mark.given_at? {
        GivenAt::Here(_) => None,
        GivenAt::Item { .. } => {
            let item = taken(file, mark.what, from.written(mark.bytes))?;
            item.named.map(|named| named.0)
        }
        GivenAt::Parameter { item, .. } => {
            let what = from.mark_from(item.0)?.what;
            let of = taken(file, what, from.written(item))?;
            let name = from.written(mark.bytes);
            let named = |at: &&(u32, u32)| file.written(**at) == name;
            of.params.iter().find(named).map(|at| at.0)
        }
    }
}

/// Whether what a file gives at a byte may be named by a file that uses it: a
/// function, an action or a `let` whose name does not begin with `_`, and a parameter
/// of the head of such a function or action.
pub(crate) fn taken_by_others(file: &Looked, at: u32) -> bool {
    file.marks.items.iter().any(|item| {
        let open = matches!(
            &item.name,
            Some((What::Function | What::Action | What::Let, name)) if !name.starts_with('_')
        );
        let is_name = item.named.is_some_and(|named| named.0 == at);
        open && (is_name || item.params.iter().any(|param| param.0 == at))
    })
}

/// The places of a file that name what the file gives at a byte, in their order: the
/// place that gives it among them, and a key in quotes that names it.
pub(crate) fn uses_here(file: &Looked, at: u32) -> Vec<(u32, u32)> {
    let names = |mark: &&Mark| mark.given_at == Some(GivenAt::Here(at));
    let marks = file.marks.marks.iter();
    let marks = marks.filter(names).map(|mark| mark.bytes);
    let quoted = file.marks.quoted.iter();
    let quoted = quoted
        .filter(|(_, given)| *given == at)
        .map(|(bytes, _)| *bytes);
    let mut places: Vec<(u32, u32)> = marks.chain(quoted).collect();
    places.sort();
    places
}

/// The bytes at which a text gives its names for a file: one for each `use` of it.
/// `is_file` says of the path of a `use` whether it is that file.
fn names_for(user: &Looked, is_file: impl Fn(&str) -> bool) -> Vec<u32> {
    let names = user.marks.items.iter().filter_map(|item| {
        let (path, _) = item.path.as_ref()?;
        is_file(path).then_some(item.named?.0)
    });
    names.collect()
}

/// The name for a file that a mark names something of: the byte at which the text
/// gives that name.
const fn of_file(mark: &Mark) -> Option<u32> {
    match mark.given_at {
        Some(GivenAt::Item { file } | GivenAt::Parameter { file, .. }) => Some(file),
        _ => None,
    }
}

/// The places of a text that name what a file gives at a byte, in their order, and
/// nothing for a text that does not use the file. `is_file` says of the path of a
/// `use` whether it is that file.
pub(crate) fn uses_from(
    user: &Looked,
    file: &Looked,
    at: u32,
    is_file: impl Fn(&str) -> bool,
) -> Option<Vec<(u32, u32)>> {
    let names_for_file = names_for(user, is_file);
    if names_for_file.is_empty() {
        return None;
    }
    let names = |mark: &&Mark| {
        of_file(mark).is_some_and(|of| names_for_file.contains(&of))
            && given_in(file, user, mark) == Some(at)
    };
    let marks = user.marks.marks.iter();
    Some(marks.filter(names).map(|mark| mark.bytes).collect())
}

/// Whether each place of a text that names something of a file names what it named,
/// once a name of the file is written in another way: `user` is the text as it was
/// and as it then is, with as many marks, and `file` the file likewise, whose bytes
/// have moved by `moves`. Otherwise the byte, in the text as it then is, of the
/// first place that names something else. A place that named nothing the file gives
/// is one of them where it then names something.
pub(crate) fn names_as_before(
    user: (&Looked, &Looked),
    file: (&Looked, &Looked),
    moves: &Moves<'_>,
    is_file: impl Fn(&str) -> bool,
) -> Result<(), u32> {
    let names_for_file = names_for(user.0, is_file);
    if names_for_file.is_empty() {
        return Ok(());
    }
    let marks = user.0.marks.marks.iter().zip(&user.1.marks.marks);
    for (was, is) in marks {
        if !of_file(was).is_some_and(|of| names_for_file.contains(&of)) {
            continue;
        }
        let named = given_in(file.0, user.0, was).map(|at| moves.to(at));
        if named != given_in(file.1, user.1, is) {
            return Err(is.bytes.0);
        }
    }
    Ok(())
}

/// Where the bytes of a text stand once some parts of the text, in their order, are
/// each written as a name of `len` bytes.
#[derive(Debug)]
pub(crate) struct Moves<'a> {
    parts: &'a [(u32, u32)],
    /// By how much what stands after each part has moved.
    by: Vec<i64>,
    len: u32,
}

impl<'a> Moves<'a> {
    pub(crate) fn new(parts: &'a [(u32, u32)], len: u32) -> Self {
        let mut moved = 0i64;
        let by = parts.iter().map(|&(start, end)| {
            moved += i64::from(len) - i64::from(end - start);
            moved
        });
        let by = by.collect();
        Self { parts, by, len }
    }

    /// Where a byte stands. A byte inside a part is no further than the end of the
    /// name. A text may name one thing a hundred thousand times, and each mark of
    /// it is moved: the part before a byte is found by halving.
    pub(crate) fn to(&self, at: u32) -> u32 {
        let begun = self.parts.partition_point(|part| part.0 < at);
        let Some(last) = begun.checked_sub(1) else {
            return at;
        };
        let (start, end) = self.parts[last];
        if at < end {
            let before = last.checked_sub(1).map_or(0, |before| self.by[before]);
            return (i64::from(start) + before) as u32 + self.len.min(at - start);
        }
        (i64::from(at) + self.by[last]) as u32
    }

    /// Where some bytes stand.
    pub(crate) fn part(&self, bytes: (u32, u32)) -> (u32, u32) {
        (self.to(bytes.0), self.to(bytes.1))
    }
}

/// How many bytes a text has once some of its parts are each written as a name.
pub(crate) fn len_renamed(text: &str, parts: &[(u32, u32)], name: &str) -> u64 {
    let gone: u64 = parts.iter().map(|part| u64::from(part.1 - part.0)).sum();
    (text.len() as u64).saturating_sub(gone) + parts.len() as u64 * name.len() as u64
}

/// A text with some of its parts, in their order, each written as a name.
pub(crate) fn renamed(text: &str, parts: &[(u32, u32)], name: &str) -> String {
    let len = usize::try_from(len_renamed(text, parts, name)).unwrap_or_default();
    let mut written = String::with_capacity(len);
    let mut from = 0;
    for &(start, end) in parts {
        written.push_str(text.get(from..start as usize).unwrap_or_default());
        written.push_str(name);
        from = end as usize;
    }
    written.push_str(text.get(from..).unwrap_or_default());
    written
}

/// Whether the marks of a text are those that it had before some of its parts were
/// written as a name: as many, each what it was, where it was, and given where it
/// was. Otherwise the byte of the new text at which the first mark differs.
pub(crate) fn same_marks(before: &Marks, moves: &Moves<'_>, after: &Marks) -> Result<(), u32> {
    let to = |at: u32| moves.to(at);
    let expected = before.marks.iter().map(|mark| Mark {
        bytes: (to(mark.bytes.0), to(mark.bytes.1)),
        given_at: mark.given_at.map(|given| match given {
            GivenAt::Here(at) => GivenAt::Here(to(at)),
            GivenAt::Item { file } => GivenAt::Item { file: to(file) },
            GivenAt::Parameter { file, item } => GivenAt::Parameter {
                file: to(file),
                item: (to(item.0), to(item.1)),
            },
        }),
        ..*mark
    });
    let mut now = after.marks.iter();
    for was in expected {
        match now.next() {
            Some(is) if *is == was => {}
            Some(is) => return Err(is.bytes.0.min(was.bytes.0)),
            None => return Err(was.bytes.0),
        }
    }
    match now.next() {
        Some(more) => Err(more.bytes.0),
        None if before.whole == after.whole => Ok(()),
        None => Err(0),
    }
}

/// A finding by which a text does not read as it did.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Other<'a> {
    /// One that the text has with the name, and had not.
    New(&'a Finding),
    /// One that the text had, and has no more.
    Gone(&'a Finding),
}

/// Whether the findings of a text are those that it had before some of its parts
/// were written as a name: as many, each with its code and its level, where it was.
/// Otherwise the first that it had not, or, where it has no such, the first that it
/// has no more.
pub(crate) fn same_findings<'a>(
    before: &'a [Finding],
    moves: &Moves<'_>,
    after: &'a [Finding],
) -> Result<(), Other<'a>> {
    let then = |was: &Finding| (moves.part(was.bytes), was.code, was.level);
    let mut had: HashMap<_, usize> = HashMap::default();
    for was in before {
        *had.entry(then(was)).or_default() += 1;
    }
    for is in after {
        match had.get_mut(&(is.bytes, is.code, is.level)) {
            Some(left) if *left > 0 => *left -= 1,
            _ => return Err(Other::New(is)),
        }
    }
    let left = |was: &&Finding| had.get(&then(was)).is_some_and(|left| *left > 0);
    before
        .iter()
        .find(left)
        .map_or(Ok(()), |was| Err(Other::Gone(was)))
}

#[cfg(test)]
mod tests {
    use cotl_core::{Code, Level};

    use super::*;

    #[test]
    fn a_byte_moves_with_the_parts_before_it() {
        // `ab` at 2 and `ab` at 8, each written with five bytes.
        let parts = [(2, 4), (8, 10)];
        let moves = Moves::new(&parts, 5);
        let to = |at: u32| moves.to(at);
        assert_eq!([to(0), to(2)], [0, 2]);
        assert_eq!([to(3), to(4), to(6)], [3, 7, 9]);
        assert_eq!([to(8), to(10), to(12)], [11, 16, 18]);
        // A shorter name: a byte inside a part is no further than the name's end.
        let moves = Moves::new(&parts, 1);
        let to = |at: u32| moves.to(at);
        assert_eq!(
            [to(2), to(3), to(4), to(8), to(9), to(10)],
            [2, 3, 3, 7, 8, 8]
        );
        assert_eq!(
            renamed("x ab y ab z", &[(2, 4), (7, 9)], "hello"),
            "x hello y hello z"
        );
        assert_eq!(renamed("ab", &[(0, 2)], ""), "");
        assert_eq!(renamed("ab", &[], "c"), "ab");
        assert_eq!(len_renamed("x ab y ab z", &[(2, 4), (7, 9)], "hello"), 17);
        // No part: nothing moves.
        assert_eq!(Moves::new(&[], 3).to(7), 7);
    }

    #[test]
    fn the_marks_of_a_text_are_held_each_to_what_it_was_where_it_was() {
        // `ab` at 2 is written with five bytes: what stands after it is 3 further.
        let parts = [(2, 4)];
        let moves = Moves::new(&parts, 5);
        let here = |at: u32| Some(GivenAt::Here(at));
        let mark = |what: What, bytes: (u32, u32), given_at: Option<GivenAt>| Mark {
            what,
            given: false,
            bytes,
            given_at,
        };
        let marks = |marks: Vec<Mark>| Marks {
            marks,
            whole: true,
            ..Marks::default()
        };
        let of_file = |file: u32| Some(GivenAt::Item { file });
        let before = marks(vec![
            mark(What::Let, (2, 4), here(2)),
            mark(What::Let, (8, 10), here(2)),
            mark(What::Function, (12, 13), of_file(6)),
        ]);
        let moved = || {
            marks(vec![
                mark(What::Let, (2, 7), here(2)),
                mark(What::Let, (11, 13), here(2)),
                mark(What::Function, (15, 16), of_file(9)),
            ])
        };
        assert_eq!(same_marks(&before, &moves, &moved()), Ok(()));
        // A mark that is given elsewhere, one that is something else, and one that
        // stands elsewhere: the byte of the first that differs.
        let mut other = moved();
        other.marks[1].given_at = here(11);
        assert_eq!(same_marks(&before, &moves, &other), Err(11));
        let mut other = moved();
        other.marks[1].what = What::Parameter;
        assert_eq!(same_marks(&before, &moves, &other), Err(11));
        let mut other = moved();
        other.marks[2].given_at = of_file(6);
        assert_eq!(same_marks(&before, &moves, &other), Err(15));
        let mut other = moved();
        other.marks[2].bytes = (16, 17);
        assert_eq!(same_marks(&before, &moves, &other), Err(15));
        // One fewer, one more, and a text of which a part is given up.
        let mut other = moved();
        other.marks.pop();
        assert_eq!(same_marks(&before, &moves, &other), Err(15));
        let mut other = moved();
        other.marks.push(mark(What::Number, (20, 21), None));
        assert_eq!(same_marks(&before, &moves, &other), Err(20));
        let mut other = moved();
        other.whole = false;
        assert_eq!(same_marks(&before, &moves, &other), Err(0));
    }

    fn finding(bytes: (u32, u32), code: Code, level: Level) -> Finding {
        let mut of = cotl_core::read_text("(").remove(0);
        (of.bytes, of.level, of.code) = (bytes, level, code);
        (of.message, of.hint, of.fix) = (String::new(), None, None);
        of
    }

    #[test]
    fn the_findings_of_a_text_are_held_as_a_set_that_moved() {
        // `ab` at 2 is written with five bytes: what stands after it is 3 further.
        let parts = [(2, 4)];
        let moves = Moves::new(&parts, 5);
        let (error, warning) = (Level::Error, Level::Warning);
        let before = [
            finding((0, 1), Code::NoFact, error),
            finding((6, 8), Code::NoFunction, error),
            finding((6, 8), Code::PlainBraces, warning),
        ];
        let moved = [
            finding((0, 1), Code::NoFact, error),
            finding((9, 11), Code::NoFunction, error),
            finding((9, 11), Code::PlainBraces, warning),
        ];
        assert_eq!(same_findings(&before, &moves, &moved), Ok(()));
        // The order in which they are found says nothing.
        let turned = [moved[2].clone(), moved[0].clone(), moved[1].clone()];
        assert_eq!(same_findings(&before, &moves, &turned), Ok(()));
        // One that did not move with the text, one of another code and one of
        // another level are each another finding.
        for other in [
            finding((6, 8), Code::NoFunction, error),
            finding((9, 11), Code::NoAction, error),
            finding((9, 11), Code::NoFunction, warning),
        ] {
            let after = [moved[0].clone(), other.clone(), moved[2].clone()];
            let found = same_findings(&before, &moves, &after);
            assert_eq!(found, Err(Other::New(&other)));
        }
        // One more is said, and one fewer: the one that is gone, as it stood.
        let more = [moved[0].clone(), moved[0].clone()];
        let found = same_findings(&before[..1], &moves, &more);
        assert_eq!(found, Err(Other::New(&more[1])));
        let found = same_findings(&before, &moves, &moved[..2]);
        assert_eq!(found, Err(Other::Gone(&before[2])));
        // One that came is said before one that went.
        let after = [moved[0].clone(), finding((3, 4), Code::Syntax, error)];
        let found = same_findings(&before, &moves, &after);
        assert_eq!(found, Err(Other::New(&after[1])));
    }
}

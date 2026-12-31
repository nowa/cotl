//! What stands at a place of a document, and which names may be written there.

use cotl_core::tools::{FUNCTIONS, Function, Item, Mark, Marks, PI, What, function_named};
use cotl_core::{Entry, Host};

use crate::tables::HashSet;

/// The mark at a byte of a text: the one that holds it, or the one that ends there.
pub(crate) fn mark_at(marks: &Marks, offset: usize) -> Option<&Mark> {
    let holds = |mark: &&Mark| (mark.bytes.0 as usize) <= offset && offset < mark.bytes.1 as usize;
    let ends = |mark: &&Mark| mark.bytes.1 as usize == offset;
    let at = marks
        .marks
        .partition_point(|mark| (mark.bytes.1 as usize) < offset);
    let near = &marks.marks[at..marks.marks.len().min(at + 2)];
    near.iter().find(holds).or_else(|| near.iter().find(ends))
}

/// The name that a file gives at a byte of a text, as a mark: one that holds the
/// byte or ends there, or a key in quotes that names what the file gives. A cursor
/// that stands directly after a name stands at the name, whatever follows it.
pub(crate) fn name_at(marks: &Marks, offset: usize) -> Option<Mark> {
    let holds = |mark: &&Mark| (mark.bytes.0 as usize) <= offset && offset <= mark.bytes.1 as usize;
    let at = marks
        .marks
        .partition_point(|mark| (mark.bytes.1 as usize) < offset);
    let near = &marks.marks[at..marks.marks.len().min(at + 2)];
    let mut names = near.iter().filter(|mark| mark.given_at.is_some());
    // Of two names that touch, which no text has, the one that begins there.
    if let Some(mark) = names.rfind(holds) {
        return Some(*mark);
    }
    let holds = |bytes: (u32, u32)| (bytes.0 as usize) <= offset && offset <= bytes.1 as usize;
    let quoted = marks.quoted.iter().find(|(bytes, _)| holds(*bytes));
    quoted.map(|&(bytes, given)| Mark {
        what: What::Text,
        given: false,
        bytes,
        given_at: Some(cotl_core::tools::GivenAt::Here(given)),
    })
}

/// The item of a document that gives a name.
fn item_named<'a>(marks: &'a Marks, what: What, name: &str) -> Option<&'a Item> {
    let gives = |item: &&Item| matches!(&item.name, Some((of, own)) if *of == what && own == name);
    marks.items.iter().find(gives)
}

/// The first line of an item, as the file writes it, without the `{` of its block.
fn head_of<'a>(text: &'a str, item: &Item) -> &'a str {
    let written = text
        .get(item.bytes.0 as usize..item.bytes.1 as usize)
        .unwrap_or_default();
    let line = written.lines().next().unwrap_or_default().trim_end();
    line.strip_suffix('{').unwrap_or(line).trim_end()
}

/// What the file writes of an item, where the item is a declared record.
fn record_of<'a>(text: &'a str, item: &Item) -> Option<&'a str> {
    let written = text.get(item.bytes.0 as usize..item.bytes.1 as usize)?;
    // No other item begins with this word, and its name may stand on the line below.
    let rest = written.strip_prefix("record")?;
    rest.starts_with(char::is_whitespace)
        .then(|| written.trim_end())
}

/// What is told of a mark, as lines: the first is a head, and whether it is one of the
/// language. Nothing for a mark of which nothing is told.
fn told(text: &str, marks: &Marks, host: &Host, mark: &Mark) -> Option<(Vec<String>, bool)> {
    // A part of a name whose words stand apart tells of the name whole.
    let (name, _) = marks.name_of(text, mark)?;
    let name = name.as_ref();
    let lines = |told: String| told.lines().map(str::to_owned).collect();
    match mark.what {
        What::FunctionOfLanguage => Some((lines(function_named(name)?.described()), false)),
        What::Fact => match host.told(Entry::Fact, name) {
            None if name == PI.0 => Some((lines(PI.1.to_owned()), false)),
            told => Some((told?, false)),
        },
        What::ActionOfHost => Some((host.told(Entry::Action, name)?, false)),
        What::Event => Some((host.told(Entry::Event, name)?, false)),
        What::Function | What::Action | What::Let | What::Kept | What::Type => {
            // A record gives its name as a function does. A type is one of the language, of
            // which nothing is told, or such a record.
            let of_type = mark.what == What::Type;
            let what = if of_type { What::Function } else { mark.what };
            let item = item_named(marks, what, name)?;
            let record = record_of(text, item);
            if of_type && record.is_none() {
                return None;
            }
            // A record is shown with its fields.
            let head = record.unwrap_or_else(|| head_of(text, item));
            let mut lines = vec![head.to_owned()];
            let comment = item.comment.iter();
            lines.extend(comment.filter_map(|&(start, end)| {
                Some(text.get(start as usize..end as usize)?.trim().to_owned())
            }));
            Some((lines, true))
        }
        _ => None,
    }
}

/// What a hover shows for a mark, as Markdown: the head as a block of code, and the
/// other lines after it.
pub(crate) fn hover(text: &str, marks: &Marks, host: &Host, mark: &Mark) -> Option<String> {
    let (lines, of_language) = told(text, marks, host, mark)?;
    let (head, rest) = lines.split_first()?;
    let language = if of_language { "cotl" } else { "text" };
    let mut shown = format!("```{language}\n{head}\n```");
    // The comment of a file is prose, whose lines go on; what is told of an entry of
    // a place is a line for each thing.
    let between = if of_language { "\n" } else { "  \n" };
    let rest: Vec<&str> = rest.iter().map(|line| line.trim()).collect();
    if !rest.is_empty() {
        shown.push('\n');
        shown.push_str(&rest.join(between));
    }
    Some(shown)
}

/// A name that may be written, with the kind that the protocol has for it and, where
/// the name is whole, its head.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Offer {
    pub(crate) label: String,
    pub(crate) kind: u32,
    pub(crate) detail: Option<String>,
}

// The kinds of the protocol for a name that is offered.
const METHOD: u32 = 2;
const FUNCTION: u32 = 3;
const VARIABLE: u32 = 6;
const MODULE: u32 = 9;
const CONSTANT: u32 = 21;
const EVENT: u32 = 23;

/// A name that a place mounts, or one of the language.
#[derive(Clone, Copy)]
enum Known<'a> {
    Entry(Entry, &'a str),
    Function(&'static Function),
    /// `math.pi`.
    Pi,
}

impl<'a> Known<'a> {
    fn name(self) -> &'a str {
        match self {
            Self::Entry(_, name) => name,
            Self::Function(function) => function.name,
            Self::Pi => PI.0,
        }
    }

    /// The kind that the protocol has for it.
    fn kind(self) -> u32 {
        match self {
            Self::Entry(Entry::Action, _) => METHOD,
            Self::Entry(Entry::Event, _) => EVENT,
            Self::Entry(_, _) => VARIABLE,
            Self::Function(_) => FUNCTION,
            Self::Pi => CONSTANT,
        }
    }

    /// Its head: the first line of what the place tells of it, or how the function
    /// is called and what it gives.
    fn head(self, host: &Host) -> Option<String> {
        match self {
            Self::Entry(entry, name) => host
                .told(entry, name)
                .and_then(|lines| lines.into_iter().next()),
            Self::Function(function) => {
                Some(format!("{} gives {}", function.signature(), function.gives))
            }
            Self::Pi => PI.1.lines().next().map(str::to_owned),
        }
    }
}

/// The names of a place, and after them the functions of the language and `math.pi`.
fn known(host: &Host) -> impl Iterator<Item = Known<'_>> {
    let mounted = host.names().into_iter();
    mounted
        .map(|(entry, name)| Known::Entry(entry, name))
        .chain(FUNCTIONS.iter().map(Known::Function))
        .chain([Known::Pi])
}

/// The names that are offered so far, in the order in which they came.
#[derive(Default)]
struct Offered<'a> {
    labels: HashSet<&'a str>,
    offers: Vec<Offer>,
}

impl<'a> Offered<'a> {
    /// Offers a name where it is not empty and was not offered before. Its detail is
    /// made only then.
    fn offer(&mut self, label: &'a str, kind: u32, detail: impl FnOnce() -> Option<String>) {
        if !label.is_empty() && self.labels.insert(label) {
            self.offers.push(Offer {
                label: label.to_owned(),
                kind,
                detail: detail(),
            });
        }
    }
}

/// The names that may be written at a byte of a text, by what stands before it: after
/// a name and a dot, the words that go on such a name; otherwise the first words of
/// the names of the place and of the language, the names that the document gives, and
/// the names that are given above in the item that holds the byte.
pub(crate) fn offers(text: &str, marks: &Marks, host: &Host, offset: usize) -> Vec<Offer> {
    let before = text.get(..offset).unwrap_or(text);
    let of_name = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '.';
    // What is written of a name before the byte: the letters, digits, `_` and dots
    // that stand directly before it.
    let begun = before
        .rsplit(|c: char| !of_name(c))
        .next()
        .unwrap_or_default();
    let head = begun.rfind('.').map_or("", |dot| &begun[..=dot]);
    let mut offered = Offered::default();
    // Behind the document's own name for another file stand the names of that file, and
    // none of the place or of the language, which no file is read here to tell.
    let first = head.split('.').next().unwrap_or_default();
    let of_file = |item: &Item| matches!(&item.name, Some((What::File, name)) if name == first);
    if marks.items.iter().any(of_file) {
        return offered.offers;
    }
    for known in known(host) {
        let Some(rest) = known.name().strip_prefix(head) else {
            continue;
        };
        match rest.split_once('.') {
            Some((word, _)) => offered.offer(word, MODULE, || None),
            // The `*` of a family stands for any word, so none is offered for it.
            None if rest == "*" => {}
            None => offered.offer(rest, known.kind(), || known.head(host)),
        }
    }
    if !head.is_empty() {
        return offered.offers;
    }
    for item in &marks.items {
        let Some((what, name)) = &item.name else {
            continue;
        };
        let kind = match what {
            What::Function => FUNCTION,
            What::Action => METHOD,
            What::Let => CONSTANT,
            What::File => MODULE,
            _ => VARIABLE,
        };
        offered.offer(name, kind, || {
            let head = || match record_of(text, item) {
                // Without its fields, which may stand on the line of its name.
                Some(_) => format!("record {name}"),
                None => head_of(text, item).to_owned(),
            };
            (*what != What::File).then(head)
        });
    }
    let holds = |item: &&Item| (item.bytes.0 as usize) <= offset && offset <= item.bytes.1 as usize;
    if let Some(item) = marks.items.iter().find(holds) {
        let above = marks.marks.iter().filter(|mark| {
            mark.given
                && matches!(mark.what, What::Name | What::Parameter)
                && mark.bytes.0 >= item.bytes.0
                && (mark.bytes.1 as usize) < offset
        });
        for mark in above {
            if let Some(name) = text.get(mark.bytes.0 as usize..mark.bytes.1 as usize) {
                offered.offer(name, VARIABLE, || None);
            }
        }
    }
    offered.offers
}

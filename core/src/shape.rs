//! What the text says of an argument that is computed in part: what `cotl effects`
//! prints of it (RFC 0017, "The tool").
//!
//! A person who reads `proc.run …` does not learn which program is started, and that
//! stands in the text nearly always. So of an argument that is computed each part that
//! is written is kept, with `…` where a part is computed: `["git", "tag", …]`.
//!
//! A shape is made from the text alone, and nothing is computed for it. What it says
//! holds in every run, and it says nothing of what it does not know: `f"{…}/cotl"` is
//! some text that ends so, and not the program `cotl`.

use std::cell::OnceCell;

use crate::failure::Work;
use crate::flow::{Flow, Var, Write};
use crate::form::{At, FieldKey, Form, Node, Part};
use crate::ops;
use crate::pack::Limits;
use crate::tables::HashMap;
use crate::tree::Operator;
use crate::value::{Record, Text, Value};

/// The most parts of an argument that are looked at.
const PARTS: usize = 64;

/// The most bytes of written texts that a shape holds. A name may stand in many
/// arguments, so what is written once may be shown often.
const BYTES: usize = 1_000;

/// What the text says of a value.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Shape {
    /// The whole of it.
    Written(Value),
    /// Nothing: it is computed.
    Computed,
    /// It is a list, and this is said of each of its elements.
    List(Vec<Shape>),
    /// It is a record with these fields and no other, and this is said of each.
    Record(Vec<(Text, Shape)>),
    /// It is a text of these parts, one after another: `None` for one that is
    /// computed. No two that are written stand beside each other.
    Text(Vec<Option<Text>>),
    /// It is a list, of these one after another: lists of which something is said, and
    /// between them what is computed, of any number of elements.
    Joined(Vec<Shape>),
}

impl Shape {
    /// Whether the text says nothing of the value.
    #[must_use]
    pub const fn is_computed(&self) -> bool {
        matches!(self, Self::Computed)
    }

    /// Writes it as a file writes a value, with `…` for each part that is computed.
    pub fn write(&self, out: &mut String) {
        match self {
            Self::Written(value) => ops::write(value, out),
            Self::Computed => out.push('…'),
            Self::List(elements) => {
                out.push('[');
                for (at, element) in elements.iter().enumerate() {
                    if at > 0 {
                        out.push_str(", ");
                    }
                    element.write(out);
                }
                out.push(']');
            }
            Self::Record(fields) => {
                out.push('{');
                for (at, (name, field)) in fields.iter().enumerate() {
                    if at > 0 {
                        out.push_str(", ");
                    }
                    ops::write_name(name.as_str(), out);
                    out.push_str(": ");
                    field.write(out);
                }
                out.push('}');
            }
            Self::Text(parts) => {
                out.push_str("f\"");
                for part in parts {
                    match part {
                        Some(text) => ops::write_inside(text.as_str(), true, out),
                        None => out.push_str("{…}"),
                    }
                }
                out.push('"');
            }
            Self::Joined(parts) => {
                for (at, part) in parts.iter().enumerate() {
                    if at > 0 {
                        out.push_str(" + ");
                    }
                    part.write(out);
                }
            }
        }
    }

    /// The same as a value, so that a program need not read what [`Shape::write`]
    /// writes: a record with one field, whose name says which of them it is.
    #[must_use]
    pub(crate) fn as_value(&self) -> Value {
        let all = |of: &[Self]| Value::list(of.iter().map(Self::as_value).collect());
        let (name, value) = match self {
            Self::Written(value) => ("written", value.clone()),
            Self::Computed => ("computed", Value::bool(true)),
            Self::List(elements) => ("list", all(elements)),
            Self::Record(fields) => {
                let mut of = Record::default();
                for (name, field) in fields {
                    of.set(name.clone(), field.as_value());
                }
                ("record", Value::Record(of))
            }
            Self::Text(parts) => {
                let part = |part: &Option<Text>| part.clone().map_or(Value::None, Value::Text);
                ("text", Value::list(parts.iter().map(part).collect()))
            }
            Self::Joined(parts) => ("joined", all(parts)),
        };
        let mut one = Record::default();
        one.set(name.into(), value);
        Value::Record(one)
    }

    fn is_empty_list(&self) -> bool {
        matches!(self, Self::Written(Value::List(list)) if list.is_empty())
    }

    const fn is_text(&self) -> bool {
        matches!(self, Self::Text(_) | Self::Written(Value::Text(_)))
    }

    /// The parts of a text: one that is computed, where the text says nothing of it.
    fn into_text(self) -> Vec<Option<Text>> {
        match self {
            Self::Written(Value::Text(text)) => vec![Some(text)],
            Self::Text(parts) => parts,
            _ => vec![None],
        }
    }

    /// The elements of a shape that is a list, where each of them has its place.
    fn into_list(self) -> Result<Vec<Self>, Self> {
        match self {
            Self::Written(Value::List(list)) => {
                Ok(list.iter().cloned().map(Self::Written).collect())
            }
            Self::List(elements) => Ok(elements),
            other => Err(other),
        }
    }
}

/// The names of the files that were loaded, each worked out when it is first asked for.
pub(crate) struct Names<'a> {
    forms: &'a [Form],
    of: Vec<OnceCell<Given<'a>>>,
}

/// The names of one file.
struct Given<'a> {
    flow: Flow<'a>,
    /// The value of each name that one `let` gives and nothing changes: no `set`, not of
    /// a place inside it either. `None` for one that is written again.
    once: HashMap<Var, Option<At>>,
}

impl<'a> Names<'a> {
    pub(crate) fn new(forms: &'a [Form]) -> Self {
        Self {
            forms,
            of: forms.iter().map(|_| OnceCell::new()).collect(),
        }
    }

    /// The node whose value a name has wherever it is read.
    fn value(&self, form_at: u32, at: At, slot: u32) -> Option<At> {
        let form = form_at as usize;
        let given = self.of[form].get_or_init(|| {
            let flow = Flow::of(&self.forms[form]);
            let mut once: HashMap<Var, Option<At>> = HashMap::default();
            for written in &flow.written {
                let value = match written.write {
                    Write::Value(value) => Some(value),
                    _ => None,
                };
                once.entry(written.to)
                    .and_modify(|known| *known = None)
                    .or_insert(value);
            }
            Given { flow, once }
        });
        let name = given.flow.name(at, slot)?;
        given.once.get(&name).copied().flatten()
    }

    /// What the text says of the value of a node.
    pub(crate) fn shape(&self, form: u32, at: At) -> Shape {
        let mut left = Left {
            parts: PARTS,
            bytes: BYTES,
        };
        self.look(form, at, &mut left)
    }

    fn look(&self, form_at: u32, at: At, left: &mut Left) -> Shape {
        // Every part is counted against the one number, whatever leads to it. A `let`
        // may be read twice by the next, and that twice by the one after it.
        if left.parts == 0 {
            return Shape::Computed;
        }
        left.parts -= 1;
        let form = &self.forms[form_at as usize];
        match &form.nodes[at as usize] {
            Node::Constant(value) => left.keep(value),
            Node::Negative(_) => {
                crate::effects::written(form, at).map_or(Shape::Computed, Shape::Written)
            }
            Node::Slot(slot) => match self.value(form_at, at, *slot) {
                Some(value) => self.look(form_at, value, left),
                None => Shape::Computed,
            },
            Node::FileLet { form, number } => {
                let of = &self.forms[*form as usize].lets[*number as usize].1;
                self.look(*form, of.value, left)
            }
            Node::Let { then, .. } => self.look(form_at, *then, left),
            Node::List(items) => {
                let mut elements = Vec::new();
                for item in items {
                    if left.parts == 0 {
                        // The rest is some number of elements, and not one.
                        return joined(vec![list(elements), Shape::Computed]);
                    }
                    elements.push(self.look(form_at, *item, left));
                }
                list(elements)
            }
            Node::Record(fields) => {
                let mut known = Vec::new();
                for (key, value) in fields {
                    // With a key that is computed, or with more fields than are looked
                    // at, the names that are written are not all that it has.
                    let FieldKey::Name(name) = key else {
                        return Shape::Computed;
                    };
                    if left.parts == 0 || !left.takes(name.len()) {
                        return Shape::Computed;
                    }
                    known.push((name.clone(), self.look(form_at, *value, left)));
                }
                record(known)
            }
            Node::TextWith(parts) => {
                let mut known = Vec::new();
                for part in parts {
                    if left.parts == 0 {
                        known.push(vec![None]);
                        break;
                    }
                    left.parts -= 1;
                    match part {
                        Part::Text(text) => known.push(left.text(text)),
                        Part::Value(value) => {
                            known.push(self.look(form_at, *value, left).into_text());
                        }
                        Part::Aligned(aligned) => {
                            let said = self.look(form_at, aligned.0, left).into_text();
                            known.push(left.aligned(said, &aligned.1));
                        }
                    }
                }
                text(known.into_iter().flatten())
            }
            Node::Arithmetic {
                operator: Operator::Add,
                left: first,
                right: second,
            } => {
                let first = self.look(form_at, *first, left);
                let second = self.look(form_at, *second, left);
                joined(vec![first, second])
            }
            _ => Shape::Computed,
        }
    }
}

/// What may still be looked at, and kept.
struct Left {
    parts: usize,
    bytes: usize,
}

impl Left {
    /// Whether so many bytes may be kept, which are taken off.
    fn takes(&mut self, bytes: usize) -> bool {
        let fits = bytes <= self.bytes;
        self.bytes = self.bytes.saturating_sub(bytes);
        fits
    }

    /// A written text, up to what may be kept of it.
    fn text(&mut self, whole: &Text) -> Vec<Option<Text>> {
        let before = self.bytes;
        if self.takes(whole.len()) {
            return vec![Some(whole.clone())];
        }
        let begins = whole.as_str();
        let cut = (0..=before)
            .rev()
            .find(|&cut| begins.is_char_boundary(cut))
            .unwrap_or(0);
        vec![Some(begins[..cut].into()), None]
    }

    /// What a value of a text block is, whose later lines get the white space before its
    /// braces. Where a part of it is computed, where its lines end is not known, and nothing
    /// is said of it.
    fn aligned(&mut self, said: Vec<Option<Text>>, white: &Text) -> Vec<Option<Text>> {
        let [Some(whole)] = said.as_slice() else {
            return if said.is_empty() { said } else { vec![None] };
        };
        let mut text = whole.as_str().to_owned();
        let free = Work::new(None, Limits::default());
        let is_read = ops::align(&mut text, 0, white.as_str(), &free).is_ok();
        if is_read && self.takes(text.len() - whole.len()) {
            vec![Some(text.as_str().into())]
        } else {
            vec![None]
        }
    }

    fn keep(&mut self, value: &Value) -> Shape {
        match value {
            Value::Text(whole) => text(self.text(whole).into_iter()),
            // Another value that is written in one piece is short.
            value => Shape::Written(value.clone()),
        }
    }
}

/// A text of these parts, as short as it may be said.
fn text(parts: impl Iterator<Item = Option<Text>>) -> Shape {
    let mut known: Vec<Option<Text>> = Vec::new();
    for part in parts {
        match (known.last_mut(), part) {
            (_, Some(part)) if part.is_empty() => {}
            (Some(None), None) => {}
            (Some(Some(before)), Some(part)) => {
                let whole = format!("{}{}", before.as_str(), part.as_str());
                *before = whole.as_str().into();
            }
            (_, part) => known.push(part),
        }
    }
    match known.as_slice() {
        [] => Shape::Written(Value::text("")),
        [Some(whole)] => Shape::Written(Value::Text(whole.clone())),
        // Of a text that is computed whole nothing is said.
        [None] => Shape::Computed,
        _ => Shape::Text(known),
    }
}

/// A list of these elements, whole where each of them is.
fn list(elements: Vec<Shape>) -> Shape {
    let values: Option<Vec<Value>> = elements.iter().map(whole).collect();
    match values {
        Some(values) => Shape::Written(Value::list(values)),
        None => Shape::List(elements),
    }
}

fn record(fields: Vec<(Text, Shape)>) -> Shape {
    let mut written = Record::default();
    for (name, field) in &fields {
        match whole(field) {
            Some(value) => written.set(name.clone(), value),
            None => return Shape::Record(fields),
        }
    }
    Shape::Written(Value::Record(written))
}

fn whole(shape: &Shape) -> Option<Value> {
    match shape {
        Shape::Written(value) => Some(value.clone()),
        _ => None,
    }
}

/// What is known of `a + b`, with the parts of each of the two that are joined already.
///
/// Where one of them is a text the other is one as well, or the `+` fails and there is
/// no use: so the whole is a text with a part that is computed. A list beside something
/// that is computed is a list, of which nobody can say how many elements it has. Of
/// numbers and of times a part says little.
fn joined(parts: Vec<Shape>) -> Shape {
    let mut known: Vec<Shape> = Vec::new();
    let parts = parts.into_iter().flat_map(|part| match part {
        Shape::Joined(inside) => inside,
        other => vec![other],
    });
    // A list with nothing in it adds nothing.
    let parts = parts.filter(|part| !part.is_empty_list());
    for part in parts {
        let Some(before) = known.pop() else {
            known.push(part);
            continue;
        };
        if before.is_computed() && part.is_computed() {
            known.push(before);
        } else if before.is_text() || part.is_text() {
            let parts = [before, part].into_iter().flat_map(Shape::into_text);
            known.push(text(parts));
        } else {
            match (before.into_list(), part.into_list()) {
                (Ok(mut before), Ok(part)) => {
                    before.extend(part);
                    known.push(list(before));
                }
                (before, part) => {
                    known.extend([before, part].map(|one| one.map_or_else(|other| other, list)));
                }
            }
        }
    }
    let is_list = |part: &Shape| matches!(part, Shape::List(_) | Shape::Written(Value::List(_)));
    match known.len() {
        0 => Shape::Written(Value::list(Vec::new())),
        1 => known.pop().unwrap_or(Shape::Computed),
        _ if known.iter().any(is_list) => Shape::Joined(known),
        _ => Shape::Computed,
    }
}

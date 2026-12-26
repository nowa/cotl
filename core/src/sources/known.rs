//! What is known of a value: the answers that it is computed from, and those that
//! decide which value it is.
//!
//! Everything here has a bound, so that a file cannot be written to make it large: a
//! set names so many sources and is then the set of all, a source is told apart so many
//! fields deep, and what is known of the parts of a value is so much and is then known
//! of the whole alone. Each bound says more than there is, and never less.

use std::collections::BTreeMap;
use std::rc::Rc;

use crate::form::{At, Form};
use crate::tables::HashMap;

/// The number of a source, or of a part of one.
pub(super) type Atom = u32;

/// All that the run is given.
const ANY: Atom = Atom::MAX;

/// The most sources of a set. What is listed has fewer: a part of a source goes when
/// the whole of it comes, which is seen where the list is written.
const MOST: usize = 256;

/// How many fields deep a source is told apart, and how deep the parts of a value are.
const DEEP: usize = 3;

/// The most parts of a value that something is known of.
const PARTS: usize = 256;

/// How many sources of a set are gone through in the time that a value of a few takes.
const AT_ONCE: usize = 16;

/// Where a source comes from.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum Base {
    /// A fact, by its file and the byte at which it is read.
    Fact(u32, u32),
    /// An action of a pack, by its file and the byte of its step.
    Call(u32, u32),
    /// An argument of the action that is listed, by its place in the head and its name.
    Argument(u32, Rc<str>),
    Event,
    EventName,
    /// A kept value, by its file and its number there.
    Keep(u32, u32),
    /// A parameter of what is gone through: a use of it puts its argument there.
    Param(u32),
}

/// Sources, each once and in the order of their numbers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Set(Rc<Vec<Atom>>);

impl Set {
    pub(super) fn any() -> Self {
        Self(Rc::new(vec![ANY]))
    }

    fn of(mut all: Vec<Atom>) -> Self {
        crate::order::all(&mut all);
        all.dedup();
        if all.last() == Some(&ANY) || all.len() > MOST {
            return Self::any();
        }
        Self(Rc::new(all))
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn is_any(&self) -> bool {
        self.0.first() == Some(&ANY)
    }

    pub(super) fn atoms(&self) -> &[Atom] {
        &self.0
    }

    pub(super) fn add(&mut self, other: &Self) {
        if other.is_empty() || self.is_any() || Rc::ptr_eq(&self.0, &other.0) {
            return;
        }
        if self.is_empty() || other.is_any() {
            self.0.clone_from(&other.0);
            return;
        }
        let known = |atom| self.0.binary_search(atom).is_ok();
        if !other.0.iter().all(known) {
            *self = Self::of(self.0.iter().chain(other.0.iter()).copied().collect());
        }
    }

    /// Those of it that the other has not.
    pub(super) fn without(&self, other: &Self) -> Self {
        if self.is_any() || other.is_any() || other.is_empty() {
            return self.clone();
        }
        let has = |atom: &Atom| other.0.binary_search(atom).is_ok();
        Self(Rc::new(
            self.0.iter().copied().filter(|atom| !has(atom)).collect(),
        ))
    }

    pub(super) fn with(mut self, other: &Self) -> Self {
        self.add(other);
        self
    }
}

/// What is known of a value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Of {
    /// What the value as a whole is computed from, beside what its parts say.
    pub(super) from: Set,
    /// What decides which value it is.
    pub(super) by: Set,
    pub(super) inner: Inner,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) enum Inner {
    #[default]
    Plain,
    /// It is what a source gave, and its parts are the parts of that.
    Source(Atom),
    /// A record, and what is known of each of its fields.
    Record(Rc<BTreeMap<Rc<str>, Of>>),
    /// A list, and what is known of each of its elements.
    List(Rc<Of>),
}

impl Of {
    pub(super) fn plain(from: Set, by: Set) -> Self {
        Self {
            from,
            by,
            inner: Inner::Plain,
        }
    }

    pub(super) fn any() -> Self {
        Self::plain(Set::any(), Set::any())
    }

    fn source(atom: Atom) -> Self {
        Self {
            inner: Inner::Source(atom),
            ..Self::default()
        }
    }

    pub(super) fn list(element: Self) -> Self {
        Self::default().holding(Inner::List(Rc::new(element)))
    }

    pub(super) fn record(fields: BTreeMap<Rc<str>, Self>) -> Self {
        Self::default().holding(Inner::Record(Rc::new(fields)))
    }

    /// The same with these parts, or without them where they are more than is held of a
    /// value.
    pub(super) fn holding(mut self, inner: Inner) -> Self {
        self.inner = inner;
        let mut parts = 0;
        if self.is_large(0, &mut parts) {
            return self.folded();
        }
        self
    }

    fn is_large(&self, depth: usize, parts: &mut usize) -> bool {
        *parts += 1;
        if *parts > PARTS || depth > DEEP {
            return true;
        }
        match &self.inner {
            Inner::Plain | Inner::Source(_) => false,
            Inner::Record(fields) => fields.values().any(|of| of.is_large(depth + 1, parts)),
            Inner::List(element) => element.is_large(depth + 1, parts),
        }
    }

    /// The work that it takes to go through its parts with what is known of each.
    pub(super) fn weight(&self) -> usize {
        let own = 1 + (self.from.0.len() + self.by.0.len()) / AT_ONCE;
        match &self.inner {
            Inner::Plain | Inner::Source(_) => own,
            Inner::Record(fields) => own + fields.values().map(Self::weight).sum::<usize>(),
            Inner::List(element) => own + element.weight(),
        }
    }

    /// What it and its parts are computed from.
    pub(super) fn all_from(&self) -> Set {
        let mut all = self.from.clone();
        match &self.inner {
            Inner::Plain => {}
            Inner::Source(atom) => all.add(&Set::of(vec![*atom])),
            Inner::Record(fields) => {
                for field in fields.values() {
                    all.add(&field.all_from());
                }
            }
            Inner::List(element) => all.add(&element.all_from()),
        }
        all
    }

    /// What decides about it and about its parts.
    pub(super) fn all_by(&self) -> Set {
        let mut all = self.by.clone();
        match &self.inner {
            Inner::Plain | Inner::Source(_) => {}
            Inner::Record(fields) => {
                for field in fields.values() {
                    all.add(&field.all_by());
                }
            }
            Inner::List(element) => all.add(&element.all_by()),
        }
        all
    }

    /// Both of the two: what decides something that the value is asked for.
    pub(super) fn all(&self) -> Set {
        self.all_from().with(&self.all_by())
    }

    /// What it is computed from as a whole, its parts left out.
    pub(super) fn whole(&self) -> Set {
        let mut all = self.from.clone();
        if let Inner::Source(atom) = &self.inner {
            all.add(&Set::of(vec![*atom]));
        }
        all
    }

    /// What says how many parts it has, and that it is there at all.
    pub(super) fn itself(&self) -> Set {
        self.whole().with(&self.by)
    }

    pub(super) fn decided(mut self, by: &Set) -> Self {
        self.by.add(by);
        self
    }

    pub(super) fn folded(&self) -> Self {
        Self::plain(self.all_from(), self.all_by())
    }

    /// Takes in what a value is computed from that goes into this one as a whole.
    pub(super) fn take_in(&mut self, other: &Self) {
        self.from.add(&other.all_from());
        self.by.add(&other.all_by());
    }

    /// A value that is one of the two.
    pub(super) fn or(&self, other: &Self) -> Self {
        if self == other {
            return self.clone();
        }
        let from = self.from.clone().with(&other.from);
        let by = self.by.clone().with(&other.by);
        let inner = match (&self.inner, &other.inner) {
            (Inner::Plain, inner) | (inner, Inner::Plain) => inner.clone(),
            (Inner::Source(a), Inner::Source(b)) if a == b => Inner::Source(*a),
            (Inner::Record(a), Inner::Record(b)) => {
                let mut fields = (**a).clone();
                for (name, field) in b.iter() {
                    let known = fields.entry(name.clone()).or_default();
                    *known = known.or(field);
                }
                Inner::Record(Rc::new(fields))
            }
            (Inner::List(a), Inner::List(b)) => Inner::List(Rc::new(a.or(b))),
            _ => {
                let mut whole = self.folded();
                whole.take_in(other);
                return whole;
            }
        };
        Self::plain(from, by).holding(inner)
    }
}

/// How a use stands in a file, for the words of a source.
#[derive(Clone, Copy, Debug)]
pub(super) enum Stands<'a> {
    /// A fact, by its number in the file, with its arguments.
    Fact(u32, &'a [At]),
    /// An action of a pack, by its name.
    Action(&'a str),
}

/// The sources that were met, by their numbers, and the work that is left.
pub(super) struct Table<'a> {
    pub(super) forms: &'a [Form],
    /// For each file, the first that was loaded under its name. A file may be loaded
    /// more than once, and what it reads is the same source each time.
    first: Vec<u32>,
    atoms: Vec<(Base, Vec<Rc<str>>)>,
    numbers: HashMap<(Base, Vec<Rc<str>>), Atom>,
    /// How the uses stand that are sources.
    pub(super) stand: HashMap<(u32, u32), Stands<'a>>,
    left: u64,
}

impl<'a> Table<'a> {
    pub(super) fn new(forms: &'a [Form], work: u64) -> Self {
        let mut named: HashMap<&str, u32> = HashMap::default();
        let numbers = forms.iter().zip(0..);
        let first = numbers.map(|(form, at)| *named.entry(&*form.name).or_insert(at));
        Self {
            forms,
            first: first.collect(),
            atoms: Vec::new(),
            numbers: HashMap::default(),
            stand: HashMap::default(),
            left: work,
        }
    }

    /// Counts so much work.
    pub(super) const fn spend(&mut self, work: usize) {
        self.left = self.left.saturating_sub(work as u64);
    }

    /// Lets nothing more be worked out.
    pub(super) const fn spend_all(&mut self) {
        self.left = 0;
    }

    /// Whether the work is done that a file may ask for. Nothing more is worked out
    /// then, and every use comes from anything.
    pub(super) const fn is_spent(&self) -> bool {
        self.left == 0
    }

    /// The first file that was loaded under the name of this one.
    pub(super) fn first(&self, form: u32) -> u32 {
        self.first[form as usize]
    }

    /// Where a source comes from, and which field of it is meant.
    pub(super) fn atom(&self, atom: Atom) -> &(Base, Vec<Rc<str>>) {
        &self.atoms[atom as usize]
    }

    /// Each source that was met.
    pub(super) fn bases(&self) -> impl Iterator<Item = &Base> {
        self.atoms.iter().map(|(base, _)| base)
    }

    fn number(&mut self, base: Base, path: Vec<Rc<str>>) -> Atom {
        let key = (base, path);
        if let Some(&atom) = self.numbers.get(&key) {
            return atom;
        }
        let atom = self.atoms.len() as Atom;
        self.atoms.push(key.clone());
        self.numbers.insert(key, atom);
        atom
    }

    pub(super) fn source(&mut self, base: Base) -> Of {
        Of::source(self.number(base, Vec::new()))
    }

    /// A field of a value.
    pub(super) fn field(&mut self, of: &Of, name: &str) -> Of {
        let mut field = match &of.inner {
            Inner::Plain => Of::default(),
            Inner::Source(atom) => {
                let (base, path) = &self.atoms[*atom as usize];
                if path.len() < DEEP {
                    let (base, mut path) = (base.clone(), path.clone());
                    path.push(name.into());
                    Of::source(self.number(base, path))
                } else {
                    Of::source(*atom)
                }
            }
            Inner::Record(fields) => fields.get(name).cloned().unwrap_or_default(),
            Inner::List(element) => (**element).clone(),
        };
        field.from.add(&of.from);
        field.by.add(&of.by);
        field
    }

    /// An element of a list, or a value of a record that is gone through: of a source,
    /// the source.
    pub(super) fn element(of: &Of) -> Of {
        let mut element = match &of.inner {
            Inner::Plain | Inner::Source(_) | Inner::Record(_) => return of.elements(),
            Inner::List(element) => (**element).clone(),
        };
        element.from.add(&of.from);
        element.by.add(&of.by);
        element
    }

    /// What the argument is that stands for a parameter, or for a field of it, and
    /// `None` for a source that is none.
    fn given(&mut self, atom: Atom, args: &[Of]) -> Option<Of> {
        if atom == ANY {
            return None;
        }
        let (Base::Param(number), path) = &self.atoms[atom as usize] else {
            return None;
        };
        let mut of = args.get(*number as usize).cloned().unwrap_or_default();
        for name in path.clone() {
            of = self.field(&of, &name);
        }
        self.spend(of.weight());
        Some(of)
    }

    /// The same sources, with the arguments where the parameters stand. What decided
    /// about an argument decides about what is made from it.
    pub(super) fn put(&mut self, from: &Set, by: &Set, args: &[Of]) -> (Set, Set) {
        self.spend(1 + from.0.len() + by.0.len());
        let (mut put_from, mut put_by) = (Vec::new(), Vec::new());
        for &atom in from.atoms() {
            match self.given(atom, args) {
                None => put_from.push(atom),
                Some(of) => {
                    put_from.extend_from_slice(of.all_from().atoms());
                    put_by.extend_from_slice(of.all_by().atoms());
                }
            }
        }
        for &atom in by.atoms() {
            match self.given(atom, args) {
                None => put_by.push(atom),
                Some(of) => put_by.extend_from_slice(of.all().atoms()),
            }
        }
        (Set::of(put_from), Set::of(put_by))
    }

    /// The same of what decides something.
    pub(super) fn put_by(&mut self, by: &Set, args: &[Of]) -> Set {
        self.put(&Set::default(), by, args).1
    }

    /// The same of what is known of a value.
    pub(super) fn put_of(&mut self, of: &Of, args: &[Of]) -> Of {
        let (from, by) = self.put(&of.from, &of.by, args);
        let whole = Of::plain(from, by);
        match &of.inner {
            Inner::Plain => whole,
            Inner::Source(atom) => match self.given(*atom, args) {
                None => whole.holding(Inner::Source(*atom)),
                Some(given) => whole.or(&given),
            },
            Inner::Record(fields) => {
                let fields = fields.iter();
                let fields = fields.map(|(name, field)| (name.clone(), self.put_of(field, args)));
                let fields = fields.collect();
                whole.holding(Inner::Record(Rc::new(fields)))
            }
            Inner::List(element) => {
                let element = self.put_of(element, args);
                whole.holding(Inner::List(Rc::new(element)))
            }
        }
    }
}

impl Of {
    /// Each element of a value whose elements are not told apart.
    fn elements(&self) -> Self {
        match &self.inner {
            Inner::Record(_) => self.folded(),
            _ => self.clone(),
        }
    }
}

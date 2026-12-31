//! The kinds of a file: what is known of each value before anything runs.
//!
//! Of a value it is known that it is an `int`, a `bool` or a `num`, or nothing is known
//! of it. That follows from what the text writes into a name, from the head of a
//! function or an action of the file, whose arguments are held to it at each use, and
//! from what an operation and a function of the language give. It says what a value is
//! where it is one: an operation of ints may fail, and gives no other kind of value.
//!
//! The engine is made from this, so nothing here takes the word of a pack: a host that
//! gives another kind of value than its pack says must not lead a run astray. How what
//! is known goes on from one value to the next is [`crate::flow`].

mod versions;

pub(crate) use versions::{MOST_VERSIONS, OfUse, Versions, has_versions, of_use};

use crate::about::Spot;
use crate::fits;
use crate::flow::{Domain, Flow, Write};
use crate::form::{At, Call, Callee, FieldKey, Form, NO_PART, Node, Param};
use crate::functions::FUNCTIONS;
use crate::pack::{Kinds as Types, Range, Schema};
use crate::tree::{Operator, Quantity};
use crate::value::{Names, Text, Value};

/// What is known of a value before anything runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Known {
    /// Nothing: it may be any value.
    #[default]
    Any,
    Int,
    Bool,
    Num,
}

impl Known {
    fn of(value: &Value) -> Self {
        match value {
            Value::Int(_) => Self::Int,
            Value::Bool(_) => Self::Bool,
            Value::Num(_) => Self::Num,
            _ => Self::Any,
        }
    }

    /// Whether a value is of this kind.
    pub(crate) fn admits(self, value: &Value) -> bool {
        self == Self::Any || self == Self::of(value)
    }
}

/// What is known so far, while the kinds are worked out: `None` where nothing was
/// written yet.
type SoFar = Option<Known>;

/// What is known of a value that is one or the other.
fn either(one: SoFar, other: SoFar) -> SoFar {
    match (one, other) {
        (None, known) | (known, None) => known,
        (Some(one), Some(other)) if one == other => Some(one),
        _ => Some(Known::Any),
    }
}

/// What an operation of arithmetic gives, where it gives a value.
fn arithmetic(operator: Operator, left: SoFar, right: SoFar) -> SoFar {
    use Known::{Any, Int, Num};
    Some(match (operator, left?, right?) {
        // A division gives a `num`, of two ints as well.
        (Operator::Divide, Int | Num, Int | Num) => Num,
        (_, Int, Int) => Int,
        (_, Int | Num, Int | Num) => Num,
        _ => Any,
    })
}

/// What a parameter holds, by its head: a value of the type that the head writes. The
/// value after its `=` is held to that type where it is used, as an argument is.
fn of_param(param: &Param) -> Known {
    match &param.schema {
        Some(schema) if schema.kinds == Types::INTEGER => Known::Int,
        Some(schema) if schema.kinds == Types::BOOLEAN => Known::Bool,
        _ => Known::Any,
    }
}

/// What the engine may count on.
struct Counted<'a> {
    /// The files that this one uses, whose kinds are worked out.
    earlier: &'a [Form],
    /// The number of `range` among the functions of the language.
    range: Option<u32>,
    /// The versions of functions that uses ask for.
    asks: versions::Asks,
}

impl Counted<'_> {
    /// What is known of each element of a list that a `for` or a search goes through.
    fn element(&self, flow: &Flow<'_>, of: &[SoFar], list: At) -> SoFar {
        match &flow.form.nodes[list as usize] {
            Node::Constant(Value::List(list)) => list.iter().fold(None, |known, element| {
                either(known, Some(Known::of(element)))
            }),
            Node::List(elements) => elements
                .iter()
                .fold(None, |known, at| either(known, of[*at as usize])),
            Node::Call { function, .. } if Some(*function) == self.range => Some(Known::Int),
            _ => Some(Known::Any),
        }
    }

    /// What the name after `as` holds once its step is done. A use for each element gives a
    /// list, and one with an `else` may give `none`; the word of a pack is not taken.
    fn gave(&self, flow: &Flow<'_>, of: &[SoFar], call: &Call) -> SoFar {
        let (None, None, Callee::OfFile { form, action, .. }) =
            (&call.each, &call.otherwise, &call.action)
        else {
            return Some(Known::Any);
        };
        match self.earlier.get(*form as usize) {
            Some(earlier) => Some(earlier.actions[*action as usize].gives),
            None if (*action as usize) < flow.form.actions.len() => {
                of[flow.action(*action) as usize]
            }
            None => Some(Known::Any),
        }
    }
}

impl Domain for Counted<'_> {
    type Of = SoFar;
    const NOTHING: SoFar = None;

    fn either(&self, one: SoFar, other: SoFar) -> SoFar {
        either(one, other)
    }

    fn node(&self, flow: &Flow<'_>, of: &[SoFar], at: At) -> SoFar {
        let form = flow.form;
        let known = |at: &At| of[*at as usize];
        match &form.nodes[at as usize] {
            Node::Constant(value) => Some(Known::of(value)),
            Node::Slot(slot) => match flow.name(at, *slot) {
                Some(name) => of[name as usize],
                None => Some(Known::Any),
            },
            Node::FileLet { form: file, number } => match self.earlier.get(*file as usize) {
                Some(earlier) => {
                    let row = &earlier.lets[*number as usize].1;
                    let kind = earlier.kinds.get(row.value as usize);
                    Some(kind.copied().unwrap_or_default())
                }
                None => {
                    if let Some(version) = self.version() {
                        self.reads_outside(version, at);
                    }
                    let own = form.lets.get(*number as usize);
                    own.and_then(|(_, row)| of[row.value as usize])
                }
            },
            Node::Default { first, second, .. }
            | Node::And { first, second }
            | Node::Or { first, second } => either(known(first), known(second)),
            Node::If {
                then, otherwise, ..
            } => either(known(then), known(otherwise)),
            Node::Let { then, .. } => known(then),
            Node::Not { .. }
            | Node::Equal { .. }
            | Node::Order { .. }
            | Node::In { .. }
            | Node::Starts { .. }
            | Node::Stars { .. }
            | Node::StarsOf { .. }
            | Node::Matches { .. } => Some(Known::Bool),
            Node::Arithmetic {
                operator,
                left,
                right,
            } => arithmetic(*operator, known(left), known(right)),
            Node::Negative(value) => match known(value)? {
                plain @ (Known::Int | Known::Num) => Some(plain),
                _ => Some(Known::Any),
            },
            Node::Search { quantity, .. } => Some(match quantity {
                Quantity::Any | Quantity::All => Known::Bool,
                Quantity::Count => Known::Int,
                Quantity::First => Known::Any,
            }),
            // The table says what a function of the language gives.
            Node::Call { function, .. } => Some(match FUNCTIONS[*function as usize].gives {
                "int" => Known::Int,
                "bool" => Known::Bool,
                "num" => Known::Num,
                _ => Known::Any,
            }),
            Node::CallFile {
                form: file,
                function,
                args,
            } => self.used(flow, of, (at, *file, *function), args),
            // It fails, and gives nothing.
            Node::Unbuilt(what) if *what == NO_PART => None,
            // A kept value is what a run set, of whatever kind.
            Node::Kept { .. } => Some(Known::Any),
            Node::Fact { .. }
            | Node::Index { .. }
            | Node::List(_)
            | Node::Record(_)
            | Node::TextWith(_)
            | Node::Build { .. }
            | Node::Read { .. }
            | Node::Pattern { .. }
            | Node::Unbuilt(_) => Some(Known::Any),
        }
    }

    fn write(&self, flow: &Flow<'_>, of: &[SoFar], write: Write<'_>) -> SoFar {
        match write {
            Write::Value(value) => of[value as usize],
            Write::Element(list) => self.element(flow, of, list),
            Write::Param(param) => Some(of_param(param)),
            Write::Add { held, value } => {
                arithmetic(Operator::Add, of[held as usize], of[value as usize])
            }
            // A `set` of a place leaves the name a list or a record, which it was.
            Write::Inside => None,
            Write::Gave(call) => self.gave(flow, of, call),
            // The end of steps without a `return` gives `none`. What a function that is
            // written is given is not followed here.
            Write::End | Write::Handed(_) | Write::Stream(_) | Write::Failed | Write::Any => {
                Some(Known::Any)
            }
        }
    }
}

/// What is known in a file, before its form has it.
pub(crate) struct Worked {
    nodes: Vec<Known>,
    /// The slots of each unit, in the order in which the units are gone through.
    slots: Vec<Vec<Known>>,
    /// What each function gives, and each action.
    functions: Vec<Known>,
    actions: Vec<Known>,
    /// The versions that are asked for.
    versions: Vec<versions::Made>,
}

/// Works out the kinds of a file, with those of the files that it uses, which stand
/// before it among those that are loaded together. A function of any of them gets the versions
/// that the uses in this file ask for.
pub(crate) fn work_out(form: &mut Form, earlier: &mut [Form]) {
    let worked = worked_out(&Flow::of(form), earlier);
    worked.put(form, earlier);
}

/// The same for a file whose flow is at hand.
pub(crate) fn worked_out(flow: &Flow<'_>, earlier: &[Form]) -> Worked {
    let range = FUNCTIONS.iter().position(|function| function.is_range());
    let mut counted = Counted {
        earlier,
        range: range.map(|at| at as u32),
        asks: versions::Asks::default(),
    };
    counted.asks.are_made = true;
    let (of, versions) = versions::together(flow, &counted).unwrap_or_else(|| {
        counted.asks = versions::Asks::default();
        (flow.work_out(&counted), Vec::new())
    });
    let known: Vec<Known> = of.iter().map(|known| known.unwrap_or_default()).collect();
    let form = flow.form;
    Worked {
        slots: flow.slots(&known).map(<[Known]>::to_vec).collect(),
        functions: (0..form.functions.len())
            .map(|at| known[flow.function(at as u32) as usize])
            .collect(),
        actions: (0..form.actions.len())
            .map(|at| known[flow.action(at as u32) as usize])
            .collect(),
        nodes: known[..form.nodes.len()].to_vec(),
        versions,
    }
}

impl Worked {
    /// Writes it into the form, and the versions into those of the files that have them.
    pub(crate) fn put(self, form: &mut Form, earlier: &mut [Form]) {
        form.kinds = self.nodes;
        for (of, function, version) in self.versions {
            let form = earlier.get_mut(of as usize).unwrap_or(&mut *form);
            form.functions[function as usize].versions.push(version);
        }
        for (function, gives) in form.functions.iter_mut().zip(self.functions) {
            function.gives = gives;
        }
        for (action, gives) in form.actions.iter_mut().zip(self.actions) {
            action.gives = gives;
        }
        let mut slots = self.slots.into_iter();
        let mut next = || slots.next().unwrap_or_default();
        for (_, row) in &mut form.lets {
            row.kinds = next();
        }
        for function in &mut form.functions {
            for param in &mut function.params {
                if let Some(row) = &mut param.default {
                    row.kinds = next();
                }
            }
            function.kinds = next();
        }
        for action in &mut form.actions {
            for param in &mut action.params {
                if let Some(row) = &mut param.default {
                    row.kinds = next();
                }
            }
            action.kinds = next();
        }
    }
}

/// Whether arguments fit what an action of a pack takes, whatever the data is: each has a
/// parameter that takes every value which the argument may be, and none that is needed is
/// left out.
pub(crate) fn are_fit(
    takes: &Schema,
    (args, names): (&[(Text, At)], &Names),
    nodes: &[Node],
    kinds: &[Known],
) -> bool {
    let of_param = |(name, at): &(Text, At)| match takes.property(name.as_str()) {
        Some(param) => fits_ahead(param, *at, nodes, kinds),
        None => !takes.closed,
    };
    let is_given = |name: &String| names.place_of(name).is_some();
    args.iter().all(of_param) && takes.required.iter().all(is_given)
}

/// Whether every value that a node may be fits a schema. A value that is written is held to it
/// here, and a list or a record that is written by its parts.
///
/// It holds only where the kind is known for certain. A value that may be `none`, or that is
/// what a pack says that it gives, is of no known kind.
fn fits_ahead(schema: &Schema, at: At, nodes: &[Node], kinds: &[Known]) -> bool {
    /// A record that needs more fields than these is held to them where it is used.
    const NEEDED: usize = 64;
    if schema.takes_all() {
        return true;
    }
    let takes = |kind: Types| schema.kinds.meets(kind) && schema.one_of.is_none();
    let kind = match &nodes[at as usize] {
        Node::Constant(value) => return fits::refuses(schema, value, &Spot::Named("")).is_none(),
        Node::List(elements) => {
            let count = |range: &Range| !range.leaves_out_count(elements.len());
            let fit = |items: &Schema| {
                let mut elements = elements.iter();
                elements.all(|at| fits_ahead(items, *at, nodes, kinds))
            };
            return takes(Types::ARRAY)
                && schema.elements.as_deref().is_none_or(count)
                && schema.items.as_deref().is_none_or(fit);
        }
        Node::Record(fields) => {
            let of_field = |(key, at): &(FieldKey, At)| match key {
                FieldKey::Name(name) => match schema.property(name.as_str()) {
                    Some(property) => fits_ahead(property, *at, nodes, kinds),
                    None => !schema.closed,
                },
                FieldKey::Computed(_) => false,
            };
            let is_given = |needed: &String| {
                let mut keys = fields.iter().map(|(key, _)| key);
                keys.any(|key| matches!(key, FieldKey::Name(name) if name.as_str() == needed))
            };
            return takes(Types::OBJECT)
                && fields.iter().all(of_field)
                && schema.required.len() <= NEEDED
                && schema.required.iter().all(is_given);
        }
        Node::TextWith(_) => Types::TEXT,
        _ => match kinds[at as usize] {
            Known::Int => Types::INTEGER,
            Known::Bool => Types::BOOLEAN,
            Known::Num => Types::FRACTION,
            Known::Any => return false,
        },
    };
    schema.takes_all_of(kind)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::form::Step;
    use crate::uses::Reader;
    use crate::{Files, Host, Pack, Place, UseError, Used};

    const LIB: &str = "let limit = 3\nlet name = \"lib\"\nfn double(n: int) = n * 2\nfn half(n: int) = n / 2\nfn plain(n) = n * 2\nfn last(a, b) = b\nlet l0 = last(1, 1)\nlet l1 = last(1, true)\nlet l2 = last(true, 1)\naction third(n: int) { return n * 3 }\n";

    struct Folder;

    impl Files for Folder {
        fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
            match path {
                "lib.cotl" => Ok(Used {
                    name: path.to_owned(),
                    text: LIB.to_owned(),
                }),
                _ => Err(format!("no file `{path}`").into()),
            }
        }
    }

    /// A place of level 3 with one fact.
    fn host() -> Host {
        let pack = r#"{"pack": "p", "facts": [{"name": "ticks", "type": {"type": "integer"}}],
            "actions": [{"name": "next", "gives": {"type": "integer"},
                "params": {"type": "object"}}]}"#;
        let place = r#"{"place": "run", "level": 3, "packs": ["p"]}"#;
        let packs = vec![Pack::from_json(pack).expect("the pack")];
        Host::new(Place::from_json(place).expect("the place"), packs).expect("the host")
    }

    /// The file itself, as it is loaded at that place.
    fn form(source: &str) -> Form {
        form_at(&host(), source)
    }

    fn form_at(host: &Host, source: &str) -> Form {
        // What is known of a use that cannot go well counts as well.
        let mut folder = Folder;
        let mut reader = Reader::new(host, Some(&mut folder)).of_any_kinds();
        let (found, forms) = reader.load("kinds.cotl", source);
        let mut forms = forms.unwrap_or_else(|| panic!("{source}\n{found:#?}"));
        forms.pop().expect("the file itself")
    }

    /// What is known of each `let` and of what each function and each action gives, by their
    /// names.
    fn known(source: &str) -> Vec<(String, Known)> {
        let form = form(source);
        let lets = form.lets.iter();
        let lets = lets.map(|(name, row)| (name.to_string(), form.kinds[row.value as usize]));
        let functions = form.functions.iter();
        let functions = functions.map(|function| (function.name.to_string(), function.gives));
        let actions = form.actions.iter();
        let actions = actions.map(|action| (action.name.to_string(), action.gives));
        lets.chain(functions).chain(actions).collect()
    }

    #[track_caller]
    fn holds(source: &str, expected: &[(&str, Known)]) {
        let found = known(source);
        let found: Vec<(&str, Known)> = found
            .iter()
            .map(|(name, known)| (&**name, *known))
            .collect();
        assert_eq!(found, expected);
    }

    /// The versions of the functions of a file, in the order in which uses ask for them: the
    /// name of each, what it is given and what it gives.
    fn versions(form: &Form) -> Vec<(&str, &[Known], Known)> {
        let of = form.functions.iter().flat_map(|function| {
            let versions = function.versions.iter();
            let params = function.params.len();
            versions.map(move |version| (&*function.name, &version.given[..params], version.gives))
        });
        of.collect()
    }

    #[test]
    fn a_use_that_gives_more_has_a_version() {
        use Known::{Any, Bool, Int};
        let source = r#"
fn add(a, b) = a + b
fn typed(a: int, b) = a + b
fn twice(x) = add(x, x)
fn or_one(x, more = 1) = if x then more else 1
fn small(x: int = 1) = x
fn named(name: text, n) = n
fn only(name: text) = name
let ints = add(1, 2)
let more_ints = add(3, 4)
let text = add("x", "y")
let mixed = add(1, "x")
let one_typed = typed(1, 2)
let deeper = twice(2)
let left_out = or_one(true)
let not_left_out = or_one(true, true)
let by_name = add(2, b=1)
let num = add(1.5, 2)
let as_it_is = small(2)
let of_wrong = named(0 + 1, 2)
let not_open = only(0 + 1)
"#;
        holds(
            source,
            &[
                ("ints", Int),
                ("more_ints", Int),
                ("text", Any),
                ("mixed", Any),
                ("one_typed", Int),
                ("deeper", Int),
                ("left_out", Int),
                ("not_left_out", Any),
                ("by_name", Int),
                ("num", Any),
                ("as_it_is", Int),
                ("of_wrong", Int),
                ("not_open", Any),
                // For any use nothing more is known than before.
                ("add", Any),
                ("typed", Any),
                ("twice", Any),
                ("or_one", Any),
                ("small", Int),
                ("named", Any),
                ("only", Any),
            ],
        );
        let form = form(source);
        let mut found = versions(&form);
        found.sort_by_key(|(name, given, _)| (*name, format!("{given:?}")));
        assert_eq!(
            found,
            [
                ("add", &[Any, Int][..], Any),
                ("add", &[Int, Any], Any),
                ("add", &[Int, Int], Int),
                // An int is no text: such a use fails, and nothing is known by it.
                ("named", &[Any, Int], Int),
                ("or_one", &[Bool, Bool], Any),
                ("or_one", &[Bool, Int], Int),
                ("twice", &[Int], Int),
                ("typed", &[Int, Int], Int),
            ]
        );
    }

    #[test]
    fn functions_that_use_one_another_have_versions() {
        use Known::{Any, Bool, Int};
        let source = r#"
fn fib(n) = if n < 2 then n else fib(n - 1) + fib(n - 2)
fn even(n) = if n == 0 then true else odd(n - 1)
fn odd(n) = if n == 0 then false else even(n - 1)
fn turns(n, x) = if n == 0 then x else turns(n - 1, x == 0)
fn ends_not(n) = ends_not(n + 1)
fn halves(n) = if n == 0 then 1 else halves(n - 1) / 2
fn add(a, b) = a + b
fn all(n) {
  let sum = 0
  for i in range(n) { set sum = add(sum, i) }
  return sum
}
fn read(n) = z + n
let a = fib(9)
let b = even(4)
let c = turns(3, 1)
let d = turns(3, true)
let e = all(4)
let f = read(1)
let z = add(1, 2)
let g = if a > 100 then ends_not(1) else 1
let h = halves(3)
"#;
        holds(
            source,
            &[
                ("a", Int),
                ("b", Bool),
                ("c", Any),
                ("d", Bool),
                ("e", Int),
                ("f", Int),
                ("z", Int),
                // What never gives a value says nothing against the other part.
                ("g", Int),
                // An int or a num, as it says only by itself.
                ("h", Any),
                ("fib", Any),
                ("even", Bool),
                ("odd", Bool),
                ("turns", Any),
                ("ends_not", Any),
                ("halves", Any),
                ("add", Any),
                ("all", Int),
                ("read", Any),
            ],
        );
        let form = form(source);
        let of_turns: Vec<_> = versions(&form)
            .into_iter()
            .filter(|(name, ..)| *name == "turns")
            .collect();
        assert_eq!(
            of_turns,
            [
                ("turns", &[Int, Int][..], Any),
                ("turns", &[Int, Bool], Bool),
                // That for any use asks for one as well.
                ("turns", &[Any, Bool], Bool),
            ]
        );
    }

    #[test]
    fn a_function_has_a_few_versions_at_the_most() {
        use Known::{Bool, Int};
        let source = r#"
fn of(a, b, c) = [a, b, c]
let r0 = of(1, 1, 1)
let r1 = of(1, 1, true)
let r2 = of(1, true, 1)
let r3 = of(1, true, true)
let r4 = of(true, 1, 1)
let r5 = of(true, 1, true)
let again = of(1, 1, 1)
"#;
        // One with many parameters has none.
        let names = |count: usize| {
            let names: Vec<String> = (0..count).map(|at| format!("p{at}")).collect();
            names.join(", ")
        };
        let ones = |count: usize| vec!["1"; count].join(", ");
        let wide = format!("fn wide({}) = p0\nlet w = wide({})\n", names(17), ones(17));
        assert_eq!(versions(&form(&wide)), []);
        let less = format!("fn less({}) = p0\nlet w = less({})\n", names(16), ones(16));
        assert_eq!(versions(&form(&less)), [("less", &[Int; 16][..], Int)]);
        let form = form(source);
        let found = versions(&form);
        assert_eq!(found.len(), 4);
        assert!(found.iter().all(|(_, given, _)| given[0] == Int));
        assert!(found.iter().any(|(_, given, _)| given[1..] == [Bool, Bool]));
    }

    #[test]
    fn versions_go_through_a_long_row_of_functions() {
        use Known::{Bool, Int};
        let mut source = "fn f0(a, b) = a\n".to_owned();
        for at in 1..1_000 {
            source.push_str(&format!("fn f{at}(a, b) = f{}(b, a)\n", at - 1));
        }
        for given in ["1, 2", "1, true", "true, 1", "true, false"] {
            let at = source.lines().count();
            source.push_str(&format!("let r{at} = f999({given})\n"));
        }
        let form = form(&source);
        let lets = form.lets.iter();
        let lets: Vec<Known> = lets
            .map(|(_, row)| form.kinds[row.value as usize])
            .collect();
        // The last of them gives the second, after so many turns.
        assert_eq!(lets, [Int, Bool, Int, Bool]);
        assert_eq!(versions(&form).len(), 4_000);
    }

    #[test]
    fn a_file_that_asks_for_much_work_has_no_versions() {
        // Each `let` is known only after the one before it, and a function that reads them all
        // has a turn after each: what it reads is known a few rules later than what the next
        // version is asked for with.
        let count = 1_500;
        let mut source = "let z0 = 1\nlet y0 = z0 + 1\n".to_owned();
        for at in 1..count {
            let before = at - 1;
            source.push_str(&format!(
                "fn f{at}(x) = x\nlet z{at} = f{at}(z{before})\nlet y{at} = z{at} + 1\n"
            ));
        }
        let all: Vec<String> = (0..count).map(|at| format!("y{at}")).collect();
        source.push_str(&format!(
            "fn all(x) = [x, {}]\nlet a = all(1)\n",
            all.join(", ")
        ));
        let form = form(&source);
        assert!(versions(&form).is_empty());
        // What holds for any use is worked out as it is without them.
        let known = |at: usize| form.kinds[form.lets[at].1.value as usize];
        assert_eq!(
            [known(0), known(1), known(2)],
            [Known::Int, Known::Int, Known::Any]
        );
    }

    #[test]
    fn a_function_of_another_file_has_versions() {
        use Known::{Any, Int};
        let mut folder = Folder;
        let host = host();
        let mut reader = Reader::new(&host, Some(&mut folder)).of_any_kinds();
        let source = r#"
use "lib.cotl" as lib
let a = lib.plain(1)
let b = lib.plain("x")
"#;
        let (found, forms) = reader.load("kinds.cotl", source);
        let forms = forms.unwrap_or_else(|| panic!("{found:#?}"));
        let form = &forms[1];
        let gives = |at: usize| form.kinds[form.lets[at].1.value as usize];
        assert_eq!([gives(0), gives(1)], [Int, Any]);
        assert!(versions(&forms[0]).contains(&("plain", &[Int][..], Int)));
    }

    #[test]
    fn a_function_of_another_file_has_a_few_versions_with_those_of_that_file() {
        use Known::{Any, Bool, Int};
        let mut folder = Folder;
        let host = host();
        let mut reader = Reader::new(&host, Some(&mut folder)).of_any_kinds();
        // The file itself asked for three of `last`.
        let source = r#"
use "lib.cotl" as lib
let a = lib.last(1, 1)
let b = lib.last("x", 1)
let c = lib.last("x", true)
"#;
        let (found, forms) = reader.load("kinds.cotl", source);
        let forms = forms.unwrap_or_else(|| panic!("{found:#?}"));
        let form = &forms[1];
        let gives = |at: usize| form.kinds[form.lets[at].1.value as usize];
        assert_eq!([gives(0), gives(1), gives(2)], [Int, Int, Any]);
        let of_last = versions(&forms[0]);
        let given = of_last.iter().filter(|(name, _, _)| *name == "last");
        let given: Vec<&[Known]> = given.map(|(_, given, _)| *given).collect();
        assert_eq!(given.len(), 4);
        assert!(given.contains(&&[Any, Int][..]) && !given.contains(&&[Any, Bool][..]));
    }

    #[test]
    fn the_nodes_that_a_match_adds_have_their_kinds() {
        // Which part of `way` it takes is known only once its declaration is: the tests that
        // are written then are nodes of the file as well.
        let form = form(
            r#"
record moved { kind: "moved", by: int }
record still { kind: "still" }
record way = moved | still
fn far(w: way) = match w { moved => w.by + 1; still => 0 }
let a = far({kind: "still"})
"#,
        );
        assert_eq!(form.kinds.len(), form.nodes.len());
    }

    #[test]
    fn a_version_waits_for_what_the_file_knows_later() {
        use Known::Int;
        // What `h` gives for an int is known once the version of `last` that it asks for has had
        // its turn, and `f`, `one` and the value after `=` after that. The versions that read
        // them had their turns before.
        let source = r#"
fn last(n) = n + 1
fn h(n) = last(n)
fn f(x) = h(1)
fn of_any(a) = f("x") + a
fn with_default(x, y = one) = x + y
fn of_default(a) = with_default(a)
let one = h(1)
let r0 = of_any(1)
let r1 = of_default(1)
let r2 = with_default(1)
"#;
        let form = form(source);
        for (name, row) in form.lets.iter() {
            assert_eq!(form.kinds[row.value as usize], Int, "{name}");
        }
    }

    #[test]
    fn what_an_operation_gives() {
        use Known::{Any, Bool, Int, Num};
        holds(
            r#"
let sum = 1 + 2
let part = 1 / 2
let mixed = 1 + 2.5
let rest = 7 % 2
let less = 1 < 2
let both = less and sum == 3
let joined = "x" + "y"
let size = len("abc") + 1
let whole = int("12") * 2
let chosen = if less then 1 else 2
let either_way = if less then 1 else "x"
let with_default = none ?? 3
let from_lets = sum + size
let other_sign = -sum
let none_of = -joined
let counted = count x in [1, 2] where x > 1
let found = any x in [1, 2] where x > 1
let first_of = first x in [1, 2] where x > 1
let made = [x * 2 for x in [1, 2]]
let read = ticks + 1
"#,
            &[
                ("sum", Int),
                ("part", Num),
                ("mixed", Num),
                ("rest", Int),
                ("less", Bool),
                // `and` gives one of its two values.
                ("both", Bool),
                ("joined", Any),
                ("size", Int),
                ("whole", Int),
                ("chosen", Int),
                ("either_way", Any),
                ("with_default", Any),
                ("from_lets", Int),
                ("other_sign", Int),
                ("none_of", Any),
                ("counted", Int),
                ("found", Bool),
                ("first_of", Any),
                ("made", Any),
                // What a host gives for a fact is not held to the type of its pack.
                ("read", Any),
            ],
        );
    }

    #[test]
    fn what_a_function_of_the_file_gives() {
        use Known::{Any, Bool, Int, Num};
        holds(
            r#"
fn factorial(n: int) = if n <= 1 then 1 else n * factorial(n - 1)
fn half(n: int) = n / 2
fn same(x) = x
fn is_set(flag: bool = false) = flag
fn or_none(n: int = none) = n
fn with_text(n: int = 2, t = "x") = n
fn even(n: int) = if n == 0 then true else odd(n - 1)
fn odd(n: int) = if n == 0 then false else even(n - 1)
fn up_to(n: int) {
  let total = 0
  for i in range(n) { set total += i }
  return total
}
fn sum_of(xs) {
  let total = 0
  for x in xs { set total += x }
  return total
}
fn sign(n: int) {
  if n > 0 { return 1 } else if n < 0 { return -1 } else { return 0 }
}
fn some(n: int) {
  if n > 0 { return 1 }
}
fn changes(n: int) {
  let held = 1
  if n > 0 { set held = "one" }
  return held
}
fn grows(n: int) {
  let held = 1
  set held += 0.5
  return held
}
fn squares(n: int) {
  let most = 0
  for x in [1, 2, 3] where x < n { set most = x * x }
  return most
}
"#,
            &[
                ("factorial", Int),
                ("half", Num),
                ("same", Any),
                ("is_set", Bool),
                ("or_none", Any),
                ("with_text", Int),
                // Two functions that use one another are worked out together.
                ("even", Bool),
                ("odd", Bool),
                ("up_to", Int),
                // An element of a list that is given may be any value.
                ("sum_of", Any),
                ("sign", Int),
                // Steps that may come to their end give `none` there.
                ("some", Any),
                // A name that is set to another kind of value holds any.
                ("changes", Any),
                ("grows", Any),
                ("squares", Int),
            ],
        );
    }

    #[test]
    fn what_an_action_of_the_file_gives() {
        use Known::{Any, Bool, Int};
        holds(
            r#"
use "lib.cotl" as lib
action area(n: int) {
  let all = n * 2
  return all
}
action twice(n: int) {
  area n as one
  area one as two
  return one + two
}
action even(n: int) {
  if n == 0 { return true }
  odd n - 1 as other
  return other
}
action odd(n: int) {
  if n == 0 { return false }
  even n - 1 as other
  return other
}
action of_lib(n: int) {
  lib.third n as other
  return other
}
action waits(n: int) {
  wait 1s
  area n retry 2 as one
  return one
}
action perhaps(n: int) {
  if n > 0 { return n }
}
action through(n: int) {
  perhaps n as one
  return one
}
action or_none(n: int) {
  area n as one else pass
  return one
}
action all_of(n: int) {
  area x each x in [n] as all
  return all
}
action of_pack() {
  next as one
  return one
}
"#,
            &[
                ("area", Int),
                ("twice", Int),
                ("even", Bool),
                ("odd", Bool),
                ("of_lib", Int),
                // Also where its steps wait, or its use is tried again.
                ("waits", Int),
                ("perhaps", Any),
                ("through", Any),
                // An `else` that goes on leaves `none`, and a use for each element a list.
                ("or_none", Any),
                ("all_of", Any),
                // The word of a pack is not taken.
                ("of_pack", Any),
            ],
        );
    }

    /// Arguments that are known to fit are not looked at when the action is used: the kind of
    /// each is known for certain, and what its parameter says is no more than kinds.
    #[test]
    fn which_arguments_fit_whatever_the_data_is() {
        let pack = r#"{"pack": "p", "facts": [{"name": "ticks", "type": {"type": "integer"}}],
            "actions": [
                {"name": "take", "params": {"type": "object", "additionalProperties": false,
                    "properties": {
                        "i": {"type": "integer"}, "n": {"type": "number"},
                        "t": {"type": "string"}, "b": {"type": "boolean"}, "v": {},
                        "few": {"type": "integer", "minimum": 1, "maximum": 5},
                        "one": {"enum": ["a", "b"]}, "ls": {"enum": [[1, 2], [3]]}, "also": {"type": ["integer", "string"]},
                        "xs": {"type": "array", "items": {"type": "integer"}, "maxItems": 2},
                        "r": {"type": "object", "additionalProperties": false,
                            "required": ["i"], "properties": {"i": {"type": "integer"},
                                "of": {"type": "object", "properties": {
                                    "t": {"type": "string"}, "w": {}}}}}}}},
                {"name": "needs", "params": {"type": "object", "required": ["t"],
                    "properties": {"t": {"type": "string"}, "i": {"type": "integer"}}}}]}"#;
        let place = Place::from_json(r#"{"place": "run", "level": 3, "packs": ["p"]}"#);
        let packs = vec![Pack::from_json(pack).expect("the pack")];
        let host = Host::new(place.expect("the place"), packs).expect("the host");
        for (call, expected) in [
            ("take", true),
            ("take i=a", true),
            ("take i=a + 1", true),
            ("take n=a", true),
            ("take n=a / 2", true),
            ("take b=a > 1", true),
            ("take t=f\"{a}\"", true),
            ("take v=a", true),
            ("take also=a", true),
            ("take also=f\"{a}\"", true),
            ("needs t=f\"{a}\"", true),
            ("needs t=\"a\" i=a", true),
            // This parameter takes any value.
            ("take v=ticks", true),
            ("take v=[ticks, {a: s}]", true),
            ("take xs=[]", true),
            ("take xs=[a, a * 2]", true),
            ("take r={i: a}", true),
            ("take r={i: a, of: {t: f\"{a}\", w: s}}", true),
            // What is written is held to all that its parameter says.
            ("take t=\"a\" few=5 one=\"b\" xs=[1, 2]", true),
            // The value itself has to be looked at.
            ("take few=a", false),
            ("take one=f\"{a}\"", false),
            ("take xs=[a, s]", false),
            ("take ls=[a]", false),
            ("take r={i: a, of: {t: s}}", false),
            ("take r={i: a, (s): a}", false),
            // Its kind is not known, or a pack alone says it.
            ("take t=s", false),
            ("take i=ticks", false),
            ("take i=if a > 1 then a else none", false),
            // One of several is enough.
            ("take b=a > 1 i=ticks", false),
            ("take i=ticks b=a > 1", false),
        ] {
            let source = format!("action main(a: int, s) {{\n  {call}\n}}\n");
            let form = form_at(&host, &source);
            let steps = form.blocks.iter().flat_map(|block| &block.steps);
            let calls: Vec<bool> = steps
                .filter_map(|step| match step {
                    Step::Call(call) => match &call.action {
                        Callee::OfPack {
                            action,
                            args,
                            names,
                            ..
                        } => {
                            let takes = &form.pack_actions[*action as usize].params;
                            Some(are_fit(takes, (args, names), &form.nodes, &form.kinds))
                        }
                        Callee::OfFile { .. } => None,
                    },
                    _ => None,
                })
                .collect();
            assert_eq!(calls, [expected], "{call}");
        }
    }

    #[test]
    fn what_a_used_file_gives_has_its_kind() {
        use Known::{Any, Int, Num};
        holds(
            "use \"lib.cotl\" as lib\nlet more = lib.limit + 1\nlet named = lib.name\nlet twice = lib.double(2) + 1\nlet part = lib.half(3)\n",
            &[("more", Int), ("named", Any), ("twice", Int), ("part", Num)],
        );
    }

    /// A host whose one fact is a text, whatever its pack says.
    struct Texts;

    impl crate::Facts for Texts {
        fn fact(&mut self, _: &str, _: &[Value]) -> crate::Fallible<Value> {
            Ok(Value::text("a text"))
        }
    }

    #[test]
    fn a_value_that_is_computed_is_of_its_kind() {
        let source = r#"
fn factorial(n: int) = if n <= 1 then 1 else n * factorial(n - 1)
fn same(x) = x
fn or_none(n: int = none) = n ?? 0
fn sum_of(xs) {
  let total = 0
  for x in xs { set total += x }
  return total
}
fn some(n: int) {
  if n > 0 { return 1 }
}
fn changes(n: int) {
  let held = 1
  if n > 0 { set held = "one" }
  return held
}
let a = factorial(5) + same(1)
let b = same("x") + "y"
let c = or_none() + or_none(2)
let d = sum_of([1, 2.5]) + 1
let e = sum_of(["a", "b"])
let f = some(0) ?? some(1)
let g = changes(1) + changes(0)
let h = changes(0) + 1
let i = ticks
let j = [x for x in range(3) where x % 2 == 0][0] + 1
let k = (1 < 2 and 3) + 1
"#;
        let host = host();
        let loaded = crate::load("kinds.cotl", source, &host, &mut Folder).expect("the file");
        let form = form(source);
        let mut given = Vec::new();
        for (name, row) in &form.lets {
            let computed = loaded.compute(name, &mut Texts, &crate::Ahead(0));
            let value = computed.expect("the `let`").value;
            // The reference holds each node against its kind while it computes; this
            // holds what the whole value gave.
            if let Ok(value) = &value {
                assert!(form.kinds[row.value as usize].admits(value), "{name}");
            }
            given.push((&**name, value.is_ok()));
        }
        assert_eq!(
            given,
            [
                ("a", true),
                ("b", true),
                ("c", true),
                ("d", true),
                ("e", false),
                ("f", true),
                ("g", false),
                ("h", true),
                ("i", true),
                ("j", true),
                ("k", true),
            ]
        );
    }
}

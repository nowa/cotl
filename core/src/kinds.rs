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

use crate::flow::{Domain, Flow, Write};
use crate::form::{At, Call, Callee, Form, NO_PART, Node, Param};
use crate::functions::FUNCTIONS;
use crate::pack::Kinds as Types;
use crate::tree::{Operator, Quantity};
use crate::value::Value;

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
                ..
            } => match self.earlier.get(*file as usize) {
                Some(earlier) => Some(earlier.functions[*function as usize].gives),
                None if (*function as usize) < form.functions.len() => {
                    of[flow.function(*function) as usize]
                }
                None => Some(Known::Any),
            },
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

/// Works out the kinds of a file, with those of the files that it uses, which stand
/// before it among those that are loaded together.
pub(crate) fn work_out(form: &mut Form, earlier: &[Form]) {
    let range = FUNCTIONS.iter().position(|function| function.is_range());
    let counted = Counted {
        earlier,
        range: range.map(|at| at as u32),
    };
    let flow = Flow::of(form);
    let of = flow.work_out(&counted);
    let known: Vec<Known> = of.iter().map(|known| known.unwrap_or_default()).collect();
    let slots: Vec<Vec<Known>> = flow.slots(&known).map(<[Known]>::to_vec).collect();
    let gives: Vec<Known> = (0..form.functions.len())
        .map(|at| known[flow.function(at as u32) as usize])
        .collect();
    let gives_of_actions: Vec<Known> = (0..form.actions.len())
        .map(|at| known[flow.action(at as u32) as usize])
        .collect();
    let nodes = known[..form.nodes.len()].to_vec();
    form.kinds = nodes;
    for (function, gives) in form.functions.iter_mut().zip(gives) {
        function.gives = gives;
    }
    for (action, gives) in form.actions.iter_mut().zip(gives_of_actions) {
        action.gives = gives;
    }
    // The slots of each unit, in the order in which the units were gone through.
    let mut slots = slots.into_iter();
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::uses::Reader;
    use crate::{Files, Host, Pack, Place, UseError, Used};

    const LIB: &str = "let limit = 3\nlet name = \"lib\"\nfn double(n: int) = n * 2\nfn half(n: int) = n / 2\naction third(n: int) { return n * 3 }\n";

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
        let host = host();
        // What is known of a use that cannot go well counts as well.
        let mut folder = Folder;
        let mut reader = Reader::new(&host, Some(&mut folder)).of_any_kinds();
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

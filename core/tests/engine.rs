//! The engine where it does at once what the text does in several steps: a loop that
//! asks for its next element at its end, an element put at the end of a list, a field
//! of a record that is set, and a field that is counted up.
//!
//! In a build that checks itself, as the one of the tests is, every value is computed
//! by the reference as well, and the two are held against each other: the value or the
//! failure, the facts that were asked, and the units. So a test here computes, and says
//! what the value is. It computes at every limit of units up to the units that the
//! value takes, since what is done at once counts at once what the text counts in
//! several steps, and must stop where the text stops.

use cotl_core::{
    Ahead, Computed, Facts, Failure, FailureCode, Fallible, Files, Host, Pack, Place, UseError,
    Used, Value, load,
};

/// A host with one fact, `words`: a list of texts.
struct Words;

impl Facts for Words {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        match name {
            "words" => Ok(Value::list(
                ["x", "y", "x", "z", "x"].map(Value::text).to_vec(),
            )),
            _ => Err(Failure::new(
                FailureCode::NotThere,
                format!("no fact `{name}`"),
            )),
        }
    }
}

struct NoFiles;

impl Files for NoFiles {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Err(format!("no file `{path}`").into())
    }
}

/// A place of level 3 with the fact `words`, with a limit of units and a most of the
/// elements of a list where they are given.
fn place(units: Option<u64>, list: Option<u64>) -> Host {
    let units = units.map_or(String::new(), |units| format!(", \"units\": {units}"));
    let list = list.map_or(String::new(), |list| {
        format!(", \"limits\": {{\"list\": {list}}}")
    });
    let place =
        format!("{{\"place\": \"run\", \"level\": 3, \"packs\": [\"words\"]{units}{list}}}");
    let pack =
        Pack::from_json(r#"{"pack": "words", "facts": [{"name": "words"}]}"#).expect("the pack");
    Host::new(Place::from_json(&place).expect("the place"), vec![pack]).expect("the host")
}

/// A `let` of a file at a place.
fn computed(source: &str, name: &str, units: Option<u64>, list: Option<u64>) -> Computed {
    let loaded = load("engine.cotl", source, &place(units, list), &mut NoFiles)
        .unwrap_or_else(|findings| panic!("{source}\n{findings:#?}"));
    loaded
        .compute(name, &mut Words, &Ahead(0))
        .unwrap_or_else(|| panic!("no `let {name}` in the file"))
}

/// A value or a failure, as a line to compare.
fn shown(computed: &Computed) -> String {
    match &computed.value {
        Ok(value) => format!("{value:?}"),
        Err(failure) => format!("{:?}: {}", failure.code, failure.message),
    }
}

/// Computes each `let` of a file at every limit of units from none up to what the
/// value takes, and gives what each is with no limit. With the units that it takes, a
/// value is what it is with no limit; with one less, a limit ends it.
fn at_every_limit(source: &str, names: &[&str], list: Option<u64>) -> Vec<String> {
    names
        .iter()
        .map(|name| {
            let free = computed(source, name, None, list);
            for units in 0..=free.units {
                let held = computed(source, name, Some(units), list);
                if units == free.units {
                    assert_eq!(shown(&held), shown(&free), "{name} with {units} units");
                } else if units + 1 == free.units {
                    let code = held
                        .value
                        .as_ref()
                        .err()
                        .map(|failure| failure.code.clone());
                    assert_eq!(code, Some(FailureCode::Limit), "{name} with {units} units");
                }
            }
            shown(&free)
        })
        .collect()
}

#[test]
fn a_field_that_is_counted_up() {
    let source = r#"
fn counted(list: list) {
  let seen = {}
  for w in list {
    set seen[w] = (seen[w] ?? 0) + 1
  }
  return seen
}
let from_list = counted(["x", "y", "x", "z", "x"])
let from_parts = counted(split("x y x z x", " "))
let from_fact = counted(words)
let want = {x: 3, y: 1, z: 1}
"#;
    let all = at_every_limit(
        source,
        &["from_list", "from_parts", "from_fact", "want"],
        None,
    );
    assert_eq!(all[0], all[3]);
    assert_eq!(all[1], all[3]);
    assert_eq!(all[2], all[3]);
}

#[test]
fn a_field_that_cannot_be_counted_up_at_once() {
    // What the one instruction steps aside for: texts that are added, a field that is
    // `none`, a record that something else holds, an int past its range, a list in
    // the place of the record, and a key that a record does not take.
    let source = r#"
fn joined(list: list) {
  let seen = {}
  for w in list {
    set seen[w] = (seen[w] ?? "") + w
  }
  return seen
}
fn held(list: list) {
  let seen = {x: none, y: 2}
  let before = []
  for w in list {
    set before += [seen]
    set seen[w] = (seen[w] ?? 10) + 1
  }
  return [seen, len(before), before[0], before[3]]
}
fn past(list: list) {
  let seen = {}
  for w in list {
    set seen[w] = (seen[w] ?? 9223372036854775807) + 1
  }
  return seen
}
fn in_list(list: list) {
  let seen = [0, 0, 0]
  for at in list {
    set seen[at] = (seen[at] ?? 0) + 1
  }
  return seen
}
fn with_num(list: list) {
  let seen = {}
  for w in list {
    set seen[w] = (seen[w] ?? 0.5) + 1
  }
  return seen
}
let texts = joined(["x", "y", "x"])
let shared = held(["x", "y", "z", "x"])
let over = past(["x"]) ?? "past the range"
let places = in_list([0, 2, 2])
let no_place = in_list([0, 3]) ?? "no such place"
let odd_key = past([1]) ?? "no such key"
let nums = with_num(["x", "x"])
let want_texts = {x: "xx", y: "y"}
let want_shared = [{x: 12, y: 3, z: 11}, 4, {x: none, y: 2}, {x: 11, y: 3, z: 11}]
let want_nums = {x: 2.5}
"#;
    let names = [
        "texts",
        "shared",
        "over",
        "places",
        "no_place",
        "odd_key",
        "nums",
        "want_texts",
        "want_shared",
        "want_nums",
    ];
    let all = at_every_limit(source, &names, None);
    assert_eq!(all[0], all[7]);
    assert_eq!(all[1], all[8]);
    // No `??` takes a sum that is past its range: the data has got what was asked for.
    assert_eq!(all[2], "OutOfRange: the sum is past the range of an int");
    assert_eq!(
        all[3],
        format!(
            "{:?}",
            Value::list(vec![Value::Int(1), Value::Int(0), Value::Int(2)])
        )
    );
    assert_eq!(all[4], format!("{:?}", Value::text("no such place")));
    // A key of a kind that a record does not take is no key that is not there.
    assert_eq!(
        all[5],
        "WrongKind: a record has fields by their names, and a list, a text and bytes have places by whole numbers: a record was asked for an int"
    );
    assert_eq!(all[6], all[9]);
}

#[test]
fn an_element_put_at_the_end_of_a_list() {
    let source = r#"
fn pushed(list: list) {
  let out = []
  for w in list {
    set out += [w]
  }
  return out
}
fn kept(list: list) {
  let out = []
  let last = []
  for w in list {
    set last = out
    set out += [w]
  }
  return [out, last]
}
fn to_text(begins) {
  let out = begins
  set out += ["b"]
  return out
}
let all = pushed([1, "two", [3], none, {four: 4}])
let parts = pushed(split("a b c", " "))
let given = pushed(words)
let two = kept([1, 2, 3])
let no_list = to_text("a") ?? "a text takes no list"
let want_all = [1, "two", [3], none, {four: 4}]
let want_parts = ["a", "b", "c"]
let want_given = ["x", "y", "x", "z", "x"]
let want_two = [[1, 2, 3], [1, 2]]
"#;
    let names = [
        "all",
        "parts",
        "given",
        "two",
        "no_list",
        "want_all",
        "want_parts",
        "want_given",
        "want_two",
    ];
    let all = at_every_limit(source, &names, None);
    assert_eq!(all[0], all[5]);
    assert_eq!(all[1], all[6]);
    assert_eq!(all[2], all[7]);
    assert_eq!(all[3], all[8]);
    // Nor a kind that an operation does not take.
    assert_eq!(
        all[4],
        "WrongKind: `+` takes two numbers, two texts, two lists or bytes on both sides, or a time or a duration and a duration: these are a text and a list"
    );
}

#[test]
fn a_record_that_is_built() {
    // What a loop with a `set` makes, and what the names of a loop hold while the key
    // and the value are computed: a function of the file may read them and be used.
    let source = r#"
fn same(x) = x
fn looped(list: list) {
  let out = {}
  for w in list {
    set out[w] = [w]
  }
  return out
}
fn over(x, list: list) = [{(x): same(x) + "!" for x in list where same(x) != "y"}, x]
let built = {(w): [w] for w in words}
let want_built = looped(words)
let parts = {(same(w)): same(w) for w in split("a b a", " ") take 3}
let want_parts = {a: "a", b: "b"}
let inner = over("out", ["x", "y", "z"])
let want_inner = [{x: "x!", z: "z!"}, "out"]
let odd = {(w): 1 / (len(w) - 1) for w in ["ab", "a", "c"]} ?? "no"
let key = {(if w == "y" then 1 else w): w for w in words}
"#;
    let names = [
        "built",
        "want_built",
        "parts",
        "want_parts",
        "inner",
        "want_inner",
        "odd",
        "key",
    ];
    let all = at_every_limit(source, &names, None);
    for at in [0, 2, 4] {
        assert_eq!(all[at], all[at + 1], "{}", names[at]);
    }
    assert!(all[6].starts_with("OutOfRange: "), "{}", all[6]);
    assert_eq!(
        all[7],
        "WrongKind: a key in round brackets is a text, and this is an int"
    );
}

#[test]
fn a_list_and_a_record_at_the_most_that_they_may_hold() {
    // A list of three elements and a record of three fields are the most at this
    // place: the fourth is a limit, whichever way it is added, and no `??` takes it.
    let source = r#"
fn pushed(list: list, more: list) {
  let out = []
  for w in list {
    set out += [w]
  }
  for w in more {
    set out += [w]
  }
  return len(out)
}
fn counted(list: list, more: list) {
  let seen = {}
  for w in list {
    set seen[w] = (seen[w] ?? 0) + 1
  }
  for w in more {
    set seen[w] = (seen[w] ?? 0) + 1
  }
  return len(seen)
}
fn named(list: list, more: list) {
  let seen = {}
  for w in list {
    set seen[w] = w
  }
  for w in more {
    set seen[w] = w
  }
  return len(seen)
}
let three = pushed(["a", "b", "c"], [])
let four = pushed(split("a b c", " "), ["d"]) ?? "taken"
let counted_three = counted(["a", "b", "c"], ["a"])
let counted_four = counted(split("a b c", " "), ["d"]) ?? "taken"
let named_three = named(["a", "b", "c"], ["a"])
let named_four = named(split("a b c", " "), ["d"]) ?? "taken"
let built_three = len({(w): w for w in ["a", "b", "c"]})
"#;
    let names = [
        "three",
        "four",
        "counted_three",
        "counted_four",
        "named_three",
        "named_four",
        "built_three",
    ];
    let all = at_every_limit(source, &names, Some(3));
    for at in [0, 2, 4] {
        assert_eq!(all[at], format!("{:?}", Value::Int(3)), "{}", names[at]);
        assert!(
            all[at + 1].starts_with("Limit: "),
            "{}: {}",
            names[at + 1],
            all[at + 1]
        );
    }
    assert_eq!(all[6], format!("{:?}", Value::Int(3)));
}

#[test]
fn a_loop_that_asks_for_its_next_element_at_its_end() {
    let source = r#"
fn total(list: list) {
  let n = 0
  for x in list {
    set n += x
  }
  return n
}
fn some(list: list) {
  let n = 0
  for x in list where x > 1 take 2 {
    set n += x
  }
  return n
}
fn early(list: list) {
  for x in list {
    if x > 1 {
      return x
    }
  }
  return 0
}
fn stopped(list: list) {
  let n = 0
  for x in list {
    if x > 2 {
      break
    }
    set n += 1
  }
  return n
}
fn nested(list: list) {
  let n = 0
  for x in list {
    for y in list {
      set n += x * y
    }
  }
  return n
}
fn of_none() {
  let n = 0
  for x in [] {
    set n += 1
  }
  return n
}
fn of_range(most: int) {
  let n = 0
  for x in range(most) {
    set n += x
  }
  return n
}
fn lengths(list: list) {
  let n = 0
  for w in list {
    set n += len(w)
  }
  return n
}
fn loose(what) {
  let n = 0
  for x in what {
    set n += 1
  }
  return n
}
let a = total([1, 2, 3, 4])
let b = some([1, 2, 3, 4])
let c = early([1, 2, 3, 4])
let d = stopped([1, 2, 3, 4])
let e = nested([1, 2, 3])
let f = of_none()
let g = of_range(5)
let h = lengths(split("one two three", " "))
let i = lengths(words)
let j = loose("no list") ?? "a text is gone through by no `for`"
"#;
    let names = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"];
    let all = at_every_limit(source, &names, None);
    let ints = [10, 5, 2, 2, 36, 0, 10, 11, 5];
    for (at, int) in ints.iter().enumerate() {
        assert_eq!(all[at], format!("{:?}", Value::Int(*int)), "{}", names[at]);
    }
    assert_eq!(
        all[9],
        "WrongKind: a `for` goes through a list, and this is a text"
    );
}

/// The numbers of a `range` that is written at a loop are counted, and no list of them is
/// made. What the loop gives, what it counts and where it fails is as with the list.
#[test]
fn the_numbers_of_a_range_are_counted() {
    let source = r#"
fn sum(from: int, to: int, step: int) {
  let n = 0
  for x in range(from, to, step) {
    set n += x
  }
  return n
}
fn listed(from: int, to: int, step: int) = [x for x in range(from, to, step)]
fn beside(from: int, to: int, step: int) = (let all = range(from, to, step); [x for x in all])
fn some(n: int) {
  let out = []
  for x in range(n) where x % 2 == 1 take 2 {
    set out += [x]
  }
  return out
}
fn up_to(n) = [x for x in range(n)]
fn taken(n) = [x for x in range(3) take n]
fn pairs(n: int) {
  let out = []
  for x in range(n) {
    for y in range(x, n) {
      if y == 1 { continue }
      if y == 3 { break }
      set out += [[x, y]]
    }
  }
  return out
}
fn early(n: int) {
  for x in range(n) {
    if x == 2 { return x }
  }
}
let least = -9223372036854775807 - 1
let most = 9223372036854775807
let a = sum(0, 5, 1)
let b = sum(5, 0, -2)
let c = sum(3, 3, 1)
let d = sum(0, 5, -1)
let e = listed(10, most, most)
let f = listed(least, most, 4611686018427387904)
let g = listed(most, least, least)
let h = [listed(least, most, 4611686018427387904) == beside(least, most, 4611686018427387904), listed(most - 2, most, 1)]
let i = some(9)
let l = pairs(4)
let m = early(5)
let n = [count x in range(5) where x > 1, any x in range(3) where x == 2, all x in range(0) where x == 2]
let o = first x in range(4) where x * x > 3
let p = first x in range(4) where x > 9
let q = {(text(x)): x for x in range(5) take 2}
let r = listed(0, 5, 0) ?? "a step of 0 comes nowhere"
let s = sum(0, 5, 0)
let t = up_to(words[0])
let u = up_to(len(words) / (len(words) - 5))
let v = taken(words[0])
"#;
    let wanted = [
        ("a", "10"),
        ("b", "9"),
        ("c", "0"),
        ("d", "0"),
        ("e", "[10]"),
        (
            "f",
            "[-9223372036854775808, -4611686018427387904, 0, 4611686018427387904]",
        ),
        ("g", "[9223372036854775807, -1]"),
        ("h", "[true, [9223372036854775805, 9223372036854775806]]"),
        ("i", "[1, 3]"),
        ("l", "[[0, 0], [0, 2], [1, 2], [2, 2]]"),
        ("m", "2"),
        ("n", "[3, true, true]"),
        ("o", "2"),
        ("p", "NotThere: `first` found no such element in the list"),
        ("q", "{\"0\": 0, \"1\": 1}"),
        ("r", "OutOfRange: `range`: a step of 0 comes nowhere"),
        ("s", "OutOfRange: `range`: a step of 0 comes nowhere"),
        (
            "t",
            "WrongKind: `range` takes an int as `from`, and this is a text",
        ),
        ("u", "OutOfRange: a division by 0"),
        ("v", "WrongKind: `take` takes an int, and this is a text"),
    ];
    let names: Vec<&str> = wanted.iter().map(|(name, _)| *name).collect();
    let all = at_every_limit(source, &names, None);
    for (at, (name, value)) in wanted.iter().enumerate() {
        let of = computed(source, name, None, None).value;
        let of = of.map_or_else(|_| all[at].clone(), |value| value.written());
        assert_eq!(of, *value, "{name}");
    }
}

/// A loop over a `range` is held to the limit of a list, though none is made.
#[test]
fn a_range_with_more_numbers_than_a_list_may_have() {
    let source = "fn sum(n: int) {\n  let s = 0\n  for x in range(n) { set s += x }\n  return s\n}\nlet a = sum(4)\nlet b = sum(5)\nlet c = [x for x in range(-3, 9223372036854775807)]\n";
    let all = at_every_limit(source, &["a", "b", "c"], Some(4));
    assert_eq!(all[0], "Int(6)");
    assert_eq!(all[1], "Limit: 5 elements are over the limit of 4");
    assert_eq!(
        all[2],
        "Limit: 9223372036854775810 elements are over the limit of 4"
    );
}

#[test]
fn a_turn_of_a_loop_that_ends_at_continue() {
    // The loops of a function are made as one row: `continue` goes on with the next
    // turn of the loop that it stands in, which is a test of a `while`, the next
    // element of a `for`, and the next that its `where` and its `take` let through.
    let source = r#"
fn odds(n: int) {
  let out = []
  let i = 0
  while i < n {
    set i += 1
    if i % 2 == 0 { continue }
    set out += [i]
  }
  return out
}
fn positive(xs) {
  let t = 0
  for x in xs {
    if x < 0 { continue }
    set t += x
  }
  return t
}
fn pairs(xs) {
  let out = []
  for x in xs where x != 2 take 3 {
    for y in [1, 2] {
      if y == x { continue }
      set out += [x * 10 + y]
    }
  }
  return out
}
let a = odds(6)
let b = positive([1, -2, 3, -4])
let c = pairs([1, 2, 3, 4, 5])
let want_a = [1, 3, 5]
let want_b = 4
let want_c = [12, 31, 32, 41, 42]
"#;
    let names = ["a", "b", "c", "want_a", "want_b", "want_c"];
    let all = at_every_limit(source, &names, None);
    assert_eq!(all[0], all[3]);
    assert_eq!(all[1], all[4]);
    assert_eq!(all[2], all[5]);
}

#[test]
fn a_list_that_a_parameter_holds_as_well_is_copied() {
    // `set` changes no parameter, so a function that adds to a list that it was given
    // adds to a name of its own. The parameter holds the list as well: the list is
    // copied, and its elements are counted, whether the caller made it for the use or
    // holds it under a name.
    let source = r#"
fn longer(list: list) {
  let own = list
  set own += [0]
  return [own, list]
}
fn held() {
  let mine = [1, 2, 3]
  return [longer(mine), mine]
}
let made = longer([1, 2, 3])
let kept = held()
let want_made = [[1, 2, 3, 0], [1, 2, 3]]
let want_kept = [[[1, 2, 3, 0], [1, 2, 3]], [1, 2, 3]]
"#;
    let all = at_every_limit(source, &["made", "kept", "want_made", "want_kept"], None);
    assert_eq!(all[0], all[2]);
    assert_eq!(all[1], all[3]);
}

#[test]
fn a_use_without_places_of_values_that_fails_leaves_none_filled() {
    // What stands before `or` and `and` lies where the value goes, and the use after it
    // begins there. `small` has plain numbers alone: it ends where it begins, and what
    // lies there is let go all the same where it fails.
    let source = r#"
fn small(n: int) {
  if n > 2 { fail "past two" }
  return n
}
fn word(n: int) = if small(n) == 1 then "one" else n
let failed = false or word(3)
let given = [false or word(1), ["a"] and word(2)]
let want = ["one", 2]
"#;
    let all = at_every_limit(source, &["failed", "given", "want"], None);
    assert_eq!(all[0], "Failed: past two");
    assert_eq!(all[1], all[2]);
}

#[test]
fn an_element_that_is_compared_where_it_lies() {
    // A part of a text, an element of a list and a field of a record, compared with a
    // text: and what the one instruction steps aside for, an element that is no text,
    // a value that is none, a place that the list does not have and a field that the
    // record does not have.
    let source = r#"
fn with(list: list, word: text) {
  let n = 0
  for line in list {
    let f = split(line, " ")
    if f[1] == word {
      set n += 1
    }
    if f[-1] != "c" {
      set n += 10
    }
  }
  return n
}
fn of_values(list: list) {
  let n = 0
  for row in list {
    if row[0] == "a" {
      set n += 1
    }
    if row[1] == 2 {
      set n += 10
    }
    if row[1] == "2" {
      set n += 100
    }
  }
  return n
}
fn of_records(list: list) {
  let n = 0
  for row in list {
    if row.name == "x" {
      set n += 1
    }
    if row["kind"] != "k" {
      set n += 10
    }
  }
  return n
}
fn no_place(list: list) {
  for row in list {
    if row[5] == "a" {
      return 1
    }
  }
  return 0
}
fn no_field(row: record) {
  if row.missing == "a" {
    return 1
  }
  return 0
}
let parts = with(["a b c", "x b", "b a c"], "b")
let values = of_values([["a", 2], ["b", "2"], ["a", none]])
let records = of_records([{name: "x", kind: "k"}, {name: "y", kind: "z"}, {name: 1, kind: none}])
let far = no_place([["a"]]) ?? "no such place"
let none_such = no_field({name: "x"}) ?? "no such field"
"#;
    let names = ["parts", "values", "records", "far", "none_such"];
    let all = at_every_limit(source, &names, None);
    assert_eq!(all[0], format!("{:?}", Value::Int(12)));
    assert_eq!(all[1], format!("{:?}", Value::Int(112)));
    assert_eq!(all[2], format!("{:?}", Value::Int(21)));
    assert_eq!(all[3], format!("{:?}", Value::text("no such place")));
    assert_eq!(all[4], format!("{:?}", Value::text("no such field")));
}

#[test]
fn a_field_that_lies_elsewhere_than_in_the_record_before() {
    let source = r#"
let mixed = [{a: 1, b: 2}, {b: 3, a: 4}, {c: 0, b: 5, a: 6}, {a: 7}, {b: 9, a: 8}]
let many = [{a: x, b: x * 2} for x in range(0, 5)]
let read = json.parse("[{\"a\": 1, \"b\": 2}, {\"a\": 3, \"b\": 4}, {\"b\": 5, \"a\": 6}]")
fn sum(xs) = [x.a for x in xs]
let of_mixed = sum(mixed) + sum(many) + sum(read)
let or_none = [x.b ?? none for x in mixed]
let same = count x in read where x.b == 4
let by_name = [x["a"] for x in mixed]
let missing = [x.b for x in mixed]
"#;
    let names = ["of_mixed", "or_none", "same", "by_name", "missing"];
    let shown = at_every_limit(source, &names, None);
    assert_eq!(shown[0], shown_list("1 4 6 7 8 0 1 2 3 4 1 3 6"));
    assert_eq!(shown[1], shown_list("2 3 5 none 9"));
    assert_eq!(shown[2], "Int(1)");
    assert_eq!(shown[3], shown_list("1 4 6 7 8"));
    assert!(shown[4].starts_with("NotThere: "), "{}", shown[4]);
}

/// A list of whole numbers and of `none` as [`shown`] writes it.
fn shown_list(numbers: &str) -> String {
    let values = numbers.split(' ').map(|number| match number {
        "none" => Value::None,
        number => Value::Int(number.parse().expect("a number")),
    });
    format!("{:?}", Value::list(values.collect()))
}

#[test]
fn a_record_whose_values_are_made_before_it() {
    let source = r#"
fn turned() {
  let r = {a: 1, b: 2}
  set r = {a: r.b, b: r.a, c: {a: r.a}}
  return [r.a, r.b, r.c.a]
}
fn grown() {
  let all = [{a: x, b: 0} for x in range(0, 3)]
  set all[1].c = 5
  set all[2].b = 6
  return [len(all[0]), len(all[1]), len(all[2]), all[1].c, all[2].b, all[0].b]
}
fn fails(x) = {a: 1, b: x.no, c: 2}
let one = turned()
let two = grown()
let three = fails({a: 1})
let four = fails({no: 1}).b
"#;
    let shown = at_every_limit(source, &["one", "two", "three", "four"], None);
    assert_eq!(shown[0], shown_list("2 1 1"));
    assert_eq!(shown[1], shown_list("2 3 2 5 6 0"));
    assert!(shown[2].starts_with("NotThere: "), "{}", shown[2]);
    assert_eq!(shown[3], "Int(1)");
}

#[test]
fn whole_numbers_durations_and_times_are_sorted_with_what_is_equal_in_its_order() {
    let source = r#"
let rows = [{n: 3, t: "a"}, {n: 1, t: "b"}, {n: 3, t: "c"}, {n: -2, t: "d"}, {n: 1, t: "e"}]
let up = join([x.t for x in sort(rows, by="n")], "")
let down = join([x.t for x in sort(rows, by="n", down=true)], "")
let waits = [text(d) for d in sort([2m, 90s, 1h, 90s])]
let mixed = [text(n) for n in sort([2, 1.5, 3, 2.0, -1])]
"#;
    let shown = at_every_limit(source, &["up", "down", "waits", "mixed"], None);
    let texts = |texts: &[&str]| {
        format!(
            "{:?}",
            Value::list(texts.iter().map(|text| Value::text(*text)).collect())
        )
    };
    assert_eq!(shown[0], format!("{:?}", Value::text("dbeac")));
    assert_eq!(shown[1], format!("{:?}", Value::text("acbed")));
    assert_eq!(shown[2], texts(&["90s", "90s", "2m", "1h"]));
    assert_eq!(shown[3], texts(&["-1", "1.5", "2", "2.0", "3"]));
}

#[test]
fn a_step_and_a_comparison_that_are_done_at_once() {
    let source = r#"
fn up(n: int) {
  let i = 0
  let all = 0
  while i < n {
    set all += i
    set i += 1
  }
  return [i, all]
}
fn by_threes() {
  let i = -5
  while i < 7 { set i += 3 }
  return i
}
fn itself() {
  let i = 0
  let turns = 0
  while turns < 3 {
    set turns += 1
    set i += 1
    if i < i { return "less" }
  }
  return [i, turns]
}
fn skips(n: int) {
  let i = 0
  let odd = 0
  while i < n {
    set i += 1
    if i % 2 == 0 { continue }
    set odd += i
  }
  return odd
}
fn past() {
  let i = 9223372036854775805
  while i < 9223372036854775807 { set i += 2 }
  return i
}
fn over() {
  let i = 9223372036854775806
  while i != 0 { set i += 5 }
  return i
}
fn words(all) {
  let met = []
  for w in all {
    if w == "stop" { break }
    if w starts "a" or w in ["b", "cc"] { set met += [w] }
  }
  return met
}
let one = up(5)
let two = by_threes()
let three = itself()
let four = skips(7)
let five = past()
let six = over()
let seven = words(["ab", "b", "x", "cc", "stop", "a"])
let none_of = up(0)
"#;
    let names = [
        "one", "two", "three", "four", "five", "six", "seven", "none_of",
    ];
    let shown = at_every_limit(source, &names, None);
    assert_eq!(shown[0], shown_list("5 10"));
    assert_eq!(shown[1], "Int(7)");
    assert_eq!(shown[2], shown_list("3 3"));
    assert_eq!(shown[3], "Int(16)");
    assert_eq!(shown[4], "Int(9223372036854775807)");
    assert!(shown[5].starts_with("OutOfRange: "), "{}", shown[5]);
    assert_eq!(
        shown[6],
        format!(
            "{:?}",
            Value::list(["ab", "b", "cc"].map(Value::text).to_vec())
        )
    );
    assert_eq!(shown[7], shown_list("0 0"));
}

#[test]
fn a_text_that_is_put_together_where_it_goes() {
    let source = r#"
fn doubled(t) {
  let t = f"<{t}>"
  set t = f"{t}{len(t)}{t}"
  return t
}
let shown = f"{1}, {-2.5}, {true}, {90s}, {"in" + "side"}{""}, {[1][0]}"
let twice = doubled("ab")
let fails = f"{1}{json.parse("[1, 2]")}"
let numbers = [text(n) for n in [0, -1, 10, 9223372036854775807, -9223372036854775807 - 1]]
let long = len(f"{join(["x" for x in range(0, 300)], "")}|{7}")
"#;
    let shown = at_every_limit(
        source,
        &["shown", "twice", "fails", "numbers", "long"],
        None,
    );
    let text = |text: &str| format!("{:?}", Value::text(text));
    assert_eq!(shown[0], text("1, -2.5, true, 90s, inside, 1"));
    assert_eq!(shown[1], text("<ab>4<ab>"));
    assert!(shown[2].starts_with("WrongKind: "), "{}", shown[2]);
    let numbers = [
        "0",
        "-1",
        "10",
        "9223372036854775807",
        "-9223372036854775808",
    ];
    assert_eq!(
        shown[3],
        format!("{:?}", Value::list(numbers.map(Value::text).to_vec()))
    );
    assert_eq!(shown[4], "Int(302)");
}

#[test]
fn a_list_that_is_built_of_what_a_filter_leaves() {
    let source = r#"
let evens = [x * 2 for x in range(0, 6) where x % 2 == 0]
let first_two = [x for x in range(0, 9) where x > 3 take 2]
let nothing = [x for x in range(0, 4) where x > 9]
let named = {(text(x)): x for x in range(0, 4) where x != 2}
let sorted = sort([{n: 2}, {n: 1}], by=r => r.n)
let texts = [x for x in ["abcdefgh", "abcdefgx", "abcdefghijklmnopq", "abcdefgh-abcdefgh", "ab", "abc", ""] where x in ["abcdefgh", "abcdefghijklmnopz", "abcdefgh+abcdefgh", "ac", "abc", ""]]
"#;
    let names = ["evens", "first_two", "nothing", "named", "sorted", "texts"];
    let shown = at_every_limit(source, &names, None);
    assert_eq!(shown[0], shown_list("0 4 8"));
    assert_eq!(shown[1], shown_list("4 5"));
    assert_eq!(shown[2], format!("{:?}", Value::list(Vec::new())));
    assert_eq!(shown[3].matches("Int(").count(), 3, "{}", shown[3]);
    assert!(
        shown[4].find("Int(1)") < shown[4].find("Int(2)"),
        "{}",
        shown[4]
    );
    let texts = ["abcdefgh", "abc", ""].map(Value::text);
    assert_eq!(shown[5], format!("{:?}", Value::list(texts.to_vec())));
}

/// A match goes through its pattern for an empty text too, and where it ends as the text
/// begins. So it counts the size of the pattern once at least, in each kind of use.
#[test]
fn a_match_counts_the_size_of_its_pattern_once_at_least() {
    let uses = [
        "\"\" matches re\"(?:LONG)?\"",
        "\"hello\" matches re\"(?:LONG)?\"",
        "\"hello\" matches re\"^(?:LONG)?\"",
        "re.find(\"hello\", re\"^(?:LONG)?\")",
        "re.all(\"\", re\"(?:LONG)?\")",
        "re.all(\"hello\", re\"(?:LONG)?\")",
        "re.places(\"hello\", re\"(?:LONG)?\")",
        "re.replace(\"\", re\"(?:LONG)?\", \"-\")",
        "\"\" matches \"LONG\"",
        "\"\" matches lower(\"LONG\")",
    ];
    for used in uses {
        let with = |count: usize| format!("let x = {used}").replace("LONG", &"a".repeat(count));
        let units = |count: usize| computed(&with(count), "x", None, None).units;
        // Neither text is longer than 64 bytes, so that only the match differs.
        assert_eq!(units(60) - units(1), 59, "{used}");
        at_every_limit(&with(60), &["x"], None);
    }
    // Behind the first 64 bytes a text counts as it did.
    let of = |bytes: usize| {
        let source = format!("let x = \"{}\" matches re\"a\"", "b".repeat(bytes));
        computed(&source, "x", None, None).units
    };
    assert_eq!(
        (of(64) - of(1), of(65) - of(64), of(129) - of(65)),
        (0, 1, 1)
    );
}

/// What a seed draws counts its elements, and a draw that is passed over counts nothing.
#[test]
fn a_seed_counts_its_elements() {
    let units = |used: &str| computed(&format!("let x = {used}"), "x", None, None).units;
    for (used, like) in [
        ("random.numbers(4, 6148914691236517206, 42)", "range(4)"),
        ("random.numbers(4, 1, 42)", "range(4)"),
        ("random.numbers(0, 1, 42)", "range(0)"),
        ("random.order([1, 2, 3], 42)", "reverse([1, 2, 3])"),
    ] {
        assert_eq!(units(used), units(like), "{used}");
        at_every_limit(&format!("let x = {used}"), &["x"], None);
    }
}

/// The text says what a logarithm, a sine and a power that is a `num` count, whatever they are of. A
/// root and a power of whole numbers count as one use.
#[test]
fn what_is_worked_out_to_more_places_counts_100_units() {
    let units = |used: &str| computed(&format!("let x = {used}"), "x", None, None).units;
    let one = units("math.sqrt(2.5)");
    assert_eq!(units("pow(2, 3)"), one);
    for used in [
        "math.log(2.5)",
        "math.log(2.5, 10)",
        "math.log(1)",
        "math.exp(2.5)",
        "math.exp(0)",
        "math.sin(2.5)",
        "math.sin(0)",
        "math.cos(1000000000000000000000000.0)",
        "math.atan2(1, 2.5)",
        "math.atan2(0, 0)",
        "pow(2.5, 2.5)",
        "pow(2.5, 2)",
        "pow(2, 0.5)",
        "pow(2, 0.0)",
    ] {
        assert_eq!(units(used) - one, 99, "{used}");
        at_every_limit(&format!("let x = {used}"), &["x"], None);
    }
    // The minus before the 1 is an operation of its own.
    assert_eq!(units("pow(2, -1)") - one, 100);
}

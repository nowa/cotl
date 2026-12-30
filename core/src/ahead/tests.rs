use super::*;
use crate::failure::{FailureCode, Fallible, Work};
use crate::ops;
use crate::{Files, Finding, Limits, Pack, Place, UseError, Used, check_file};

/// One value of each kind, with no number that an operation would refuse for itself.
fn samples() -> [(Kind, Value); 9] {
    let one = |value: Value| (value.kind(), value);
    [
        one(Value::None),
        one(Value::bool(true)),
        one(Value::Int(1)),
        one(Value::num(1.5).unwrap()),
        one(Value::Duration(crate::value::Duration(1_000_000))),
        one(Value::Time(crate::value::Time(1_000_000))),
        one(Value::text("a")),
        one(Value::list(vec![Value::Int(1), Value::Int(2)])),
        one(Value::Record(crate::Record::default())),
    ]
}

/// The table of what is taken together says the same as the operations themselves: for
/// every pair of kinds, what an operation gives, and the words of its failure.
/// What stands in the number of places is gone through as every other argument is.
#[test]
fn a_name_that_is_made_in_the_number_of_places_has_its_kind() {
    for call in [
        "re.replace(\"a\", re\"a\", \"b\", exactly=len([-t for t in [\"x\"]]))",
        "re.replace(\"a\", re\"a\", m => \"b\", exactly=len([-t for t in [\"x\"]]))",
        "replace(\"a\", \"a\", \"b\", exactly=len([-t for t in [\"x\"]]))",
    ] {
        let found = of_value(call);
        assert_eq!(found.len(), 1, "{call}: {found:?}");
        assert!(found[0].contains("bad_kind"), "{call}: {found:?}");
    }
}

#[test]
fn the_pairs_are_those_of_the_operations() {
    use Operator::{Add, Divide, Multiply, Remainder, Subtract};
    let mut free = Work::new(None, Limits::default());
    let every = [
        Pairs::Arithmetic(Add),
        Pairs::Arithmetic(Subtract),
        Pairs::Arithmetic(Multiply),
        Pairs::Arithmetic(Divide),
        Pairs::Arithmetic(Remainder),
        Pairs::Order,
        Pairs::In,
        Pairs::Starts,
        Pairs::Ends,
        Pairs::Part,
        Pairs::Put,
    ];
    for does in every {
        for (left, a) in samples() {
            for (right, b) in samples() {
                let truth = |held: Fallible<bool>| held.map(Value::bool);
                let found = match does {
                    Pairs::Arithmetic(Add) => ops::add(&a, &b, &mut free),
                    Pairs::Arithmetic(Subtract) => ops::subtract(&a, &b),
                    Pairs::Arithmetic(Multiply) => ops::multiply(&a, &b),
                    Pairs::Arithmetic(Divide) => ops::divide(&a, &b),
                    Pairs::Arithmetic(Remainder) => ops::remainder(&a, &b),
                    Pairs::Order => truth(ops::order(&a, &b, &mut free).map(|_| true)),
                    Pairs::In => truth(ops::within(&a, &b, &mut free)),
                    Pairs::Starts => truth(ops::starts(&a, &b, false, &mut free)),
                    Pairs::Ends => truth(ops::starts(&a, &b, true, &mut free)),
                    Pairs::Part => ops::index(&a, &b, &crate::Ahead(0), &mut free),
                    Pairs::Put => {
                        let mut target = a.clone();
                        ops::put(
                            &mut target,
                            std::slice::from_ref(&b),
                            &Value::Int(1),
                            false,
                            &mut free,
                        )
                        .map(|()| target)
                    }
                };
                let said = does.gives(left, right);
                let what = format!("{does:?} of {left} and {right}: {found:?}");
                match &found {
                    Ok(value) if matches!(does, Pairs::Part | Pairs::Put) => {
                        assert!(said.is_some(), "{what} {value:?}");
                    }
                    Ok(value) => assert_eq!(said, Some(value.kind()), "{what}"),
                    // `none` on a side is never told of, whatever the table says.
                    Err(_) if left == Kind::None || right == Kind::None => {}
                    Err(failure) if failure.code == FailureCode::WrongKind => {
                        assert_eq!(said, None, "{what}");
                        let message = &failure.message;
                        // The two verbs of one check have one message each.
                        let says = does.says();
                        assert!(message.starts_with(says), "{message}\n{says}");
                    }
                    // The kinds are taken, and the value has not got what was asked for.
                    Err(_) => assert!(said.is_some(), "{what}"),
                }
            }
        }
    }
}

#[test]
fn what_a_function_gives_is_named_by_kinds() {
    for function in FUNCTIONS {
        let kinds = kinds_named(function.gives);
        assert_ne!(kinds, KindSet::EMPTY, "{}", function.name);
        // Every word of the table is a kind, `any` or `or`.
        let words = function.gives.split([',', ' ']);
        for word in words.filter(|word| !matches!(*word, "" | "or" | "any")) {
            assert!(
                Kind::ALL.iter().any(|kind| kind.as_str() == word),
                "`{}` gives {word}",
                function.name
            );
        }
    }
    assert_eq!(kinds_named("int, num or duration"), NEGATIVE);
    assert_eq!(kinds_named("any"), KindSet::ANY);
}

const PACK: &str = r#"{"pack": "p",
  "facts": [
    {"name": "cwd", "type": {"type": "string"}},
    {"name": "since", "type": {"type": "string", "format": "date-time"}},
    {"name": "size", "type": {"type": "number"}},
    {"name": "maybe", "type": {"type": ["string", "null"]}},
    {"name": "tags", "type": {"type": "array", "items": {"type": "string"}}},
    {"name": "front", "type": {"type": "object", "properties": {
      "pid": {"type": "integer"}, "name": {"type": "string"},
      "args": {"type": "array", "items": {"type": "object", "properties": {"n": {"type": "integer"}}}}}}},
    {"name": "unsaid"},
    {"name": "file.read", "type": {"type": "string"},
     "params": {"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}},
    {"name": "known", "type": {"type": "boolean"},
     "params": {"type": "object", "properties": {"names": {"type": "array", "items": {"type": "string"}}}}},
    {"name": "file.lines", "stream": true, "type": {"type": "string"},
     "params": {"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}}
  ],
  "actions": [
    {"name": "say", "main": "text",
     "params": {"type": "object", "properties": {"text": {"type": "string"},
       "title": {"type": ["string", "null"]}, "times": {"type": "number"}}, "required": ["text"]}},
    {"name": "run", "main": "command",
     "params": {"type": "object", "properties": {"command": {"type": "array", "items": {"type": "string"}}}},
     "gives": {"type": "object", "properties": {"out": {"type": "string"}, "code": {"type": "integer"}}}},
    {"name": "quit", "gives": false}
  ],
  "events": [
    {"name": "came", "answers": [{"name": "deny", "main": "text",
      "params": {"type": "object", "properties": {"text": {"type": "string"}, "secs": {"type": "number"},
        "codes": {"type": "array", "items": {"type": "integer"}}}}}]}
  ]
}"#;

const LIB: &str = "let names = [\"a\", \"b\"]\nlet size = len(names)\nfn half(n: num) = n / 2\nfn label(n) = f\"no. {n}\"\naction tell(what) { say what }\naction count() { return 3 }\n";

struct Folder;

impl Files for Folder {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        match path {
            "lib.cotl" => Ok(Used {
                name: path.to_owned(),
                text: LIB.to_owned(),
            }),
            _ => Err("no file is there".into()),
        }
    }
}

fn host() -> Host {
    let place = r#"{"place": "p", "level": 3, "packs": ["p"], "keeps": true}"#;
    let packs = vec![Pack::from_json(PACK).unwrap()];
    Host::new(Place::from_json(place).unwrap(), packs).unwrap()
}

fn findings(source: &str) -> Vec<Finding> {
    check_file("main.cotl", source, &host(), &mut Folder)
}

/// What is found, each as its place, its code and its message.
fn found(source: &str) -> Vec<String> {
    let shown = findings(source).into_iter().map(|finding| {
        let (at, code) = (finding.start, finding.code);
        format!("{}:{} {code} {}", at.line, at.column, finding.message)
    });
    shown.collect()
}

/// What is found in a value that is written as `let a = VALUE`.
fn of_value(value: &str) -> Vec<String> {
    found(&format!("let a = {value}\n"))
}

/// Where one of two is a fact of a pack, the other may still be a time, and is said to be one:
/// the type of the fact says nothing of it.
#[test]
fn the_type_of_a_fact_says_nothing_of_what_stands_in_its_place() {
    for value in [
        "(if size > 1 then time.parse(cwd) else cwd) * 2",
        "(if size > 1 then cwd else time.parse(cwd)) * 2",
    ] {
        let told = of_value(value);
        assert_eq!(told.len(), 1, "{value}");
        assert!(told[0].contains("a time or a text and an int"), "{told:?}");
    }
    assert!(of_value("cwd * 2")[0].contains(" a text and an int"));
}

/// What is found in the steps of an action.
fn of_steps(steps: &str) -> Vec<String> {
    found(&format!(
        "action a(given: text, any: record = {{}}) {{\n{steps}\n}}\n"
    ))
}

#[test]
fn an_argument_of_a_kind_that_is_never_taken_is_told() {
    assert_eq!(
        of_value("upper(len(cwd))"),
        ["1:15 bad_arguments `t` of `upper` takes a text, and this is an int"]
    );
    assert_eq!(
        found("let rig = {seat: 1}\nlet name = rig\nlet a = upper(name)\n"),
        ["3:15 bad_arguments `t` of `upper` takes a text, and this is a record (from line 1)"]
    );
    assert_eq!(
        of_value("sort(tags, by=len(cwd))"),
        [
            "1:23 bad_arguments `by` of `sort` takes the name of a field, as a text, or a function, and this is an int"
        ]
    );
    assert_eq!(
        of_value("re.find(size, re\"a\")"),
        ["1:17 bad_arguments `t` of `re.find` takes a text, and this is a number or a duration"]
    );
    assert_eq!(
        of_value("file.read(len(cwd))"),
        ["1:19 bad_arguments `path` of `file.read` takes a text, and this is an int"]
    );
    assert_eq!(
        found("fn f(n: int, t = \"x\") = n\nlet a = f(cwd, t=1)\n"),
        ["2:11 bad_arguments `n` of `f` takes an int, and this is a text"]
    );
    assert_eq!(
        found("fn f(n: int = len(tags) / 2) = n\n"),
        ["1:15 bad_arguments `n` of `f` takes an int, and this is a num"]
    );
    assert_eq!(
        found("on came => deny(event.n + 1, secs=cwd)\non came => deny(len(cwd))\n"),
        [
            "1:17 bad_arguments `text` of the answer `deny` takes a text, and this is a number",
            "1:35 bad_arguments `secs` of the answer `deny` takes a number, and this is a text",
            "2:17 bad_arguments `text` of the answer `deny` takes a text, and this is an int"
        ]
    );
    assert_eq!(
        of_steps("  let xs = [1]\n  say xs title=len(xs) times=since"),
        [
            "3:7 bad_arguments `text` of `say` takes a text, and this is a list (from line 2)",
            "3:16 bad_arguments `title` of `say` takes a text or none, and this is an int",
            "3:30 bad_arguments `times` of `say` takes a number, and this is a time"
        ]
    );
}

/// With a `base` the two functions take fewer kinds than the table says of them.
#[test]
fn a_value_with_a_base_is_an_int_that_is_written_or_a_text_that_is_read() {
    assert_eq!(
        found("let a = int(255, 16)\nlet b = text(2.5, len(cwd))\nlet c = int(tags, 16)\n"),
        [
            "1:13 bad_arguments `int` with a `base` takes a text as `x`, and this is an int",
            "2:14 bad_arguments `text` with a `base` takes an int as `x`, and this is a num",
            "3:13 bad_arguments `x` of `int` takes a number or a text, and this is a list"
        ]
    );
    for value in [
        "int(cwd, 16)",
        "text(len(cwd), 16)",
        "text(size, 16)",
        "int(255)",
        "text(2.5)",
        // A `base` that is `none` is none.
        "int(255, front.base)",
        "text(2.5, none)",
        "int(none, 16)",
    ] {
        let found = of_value(value);
        let told = found.iter().filter(|line| line.contains("with a `base`"));
        assert_eq!(told.count(), 0, "{value}: {found:?}");
    }
}

/// The ends of `clamp` in the wrong order, where both are written. Ends that are computed, and
/// ends of two kinds, are left to the run and to what is told of the kinds.
#[test]
fn ends_with_nothing_between_them_are_told_when_the_file_is_read() {
    let above = |at: &str| {
        format!(
            "1:{at} bad_arguments `low` of `clamp` is above its `high`, so nothing lies between them"
        )
    };
    for value in [
        "clamp(size, 3, 2)",
        "clamp(size, 3, -2)",
        "clamp(size, 0.5, 0)",
        "clamp(size, 9007199254740993, 9007199254740992.0)",
    ] {
        assert_eq!(of_value(value), [above("21")], "{value}");
    }
    assert_eq!(of_value("clamp(size, high=2, low=3)").len(), 1);
    assert_eq!(of_value("clamp(cwd, \"b\", \"a\")"), [above("20")]);
    // By their names they stand in any order, and both are marked.
    let source = "let a = clamp(size, high=2, low=3)\n";
    let of_both = findings(source);
    let (from, to) = of_both[0].bytes;
    assert_eq!(&source[from as usize..to as usize], "2, low=3");
    for value in [
        "clamp(size, 2, 3)",
        "clamp(size, 3, 3)",
        "clamp(size, 3, len(cwd))",
        "clamp(size, len(cwd), 3)",
    ] {
        assert_eq!(of_value(value), [""; 0], "{value}");
    }
}

/// What is sought goes with where it is sought: a text in a text and bytes in bytes. A list has
/// any value.
#[test]
fn a_part_that_is_sought_is_of_the_kind_of_the_whole() {
    let one = |value: &str| {
        let all = findings(&format!("let a = {value}\n"));
        let [finding] = &all[..] else {
            panic!("{value}: {all:?}")
        };
        let hint = finding.hint.clone().unwrap_or_default();
        (finding.code.as_str(), finding.message.clone(), hint)
    };
    let of = |whole: &str, given: &str| {
        format!("`what` of `find` takes {whole} where `x` is {whole}, and this is {given}")
    };
    for (value, whole, given, hint) in [
        (
            "find(cwd, 10)",
            "a text",
            "an int",
            "`text(x)` writes a value as a text",
        ),
        ("find(cwd, [1])", "a text", "a list", ""),
        (
            "find(cwd, x\"0a\")",
            "a text",
            "bytes",
            crate::functions::TEXTS_OF_BYTES,
        ),
        (
            "find(utf8.encode(cwd), 10)",
            "bytes",
            "an int",
            "one byte is sought as bytes: `x\"0a\"`",
        ),
        (
            "find(utf8.encode(cwd), 256)",
            "bytes",
            "an int",
            "a byte is from 0 to 255, and is sought as bytes: `x\"0a\"`",
        ),
        (
            "find(utf8.encode(cwd), len(cwd))",
            "bytes",
            "an int",
            "`bytes.of([n])` is the one byte that a number stands for",
        ),
        (
            "find(utf8.encode(cwd), \"\\n\")",
            "bytes",
            "a text",
            "the bytes of the text are x\"0a\", or utf8.encode(\"\\n\")",
        ),
        (
            "find(utf8.encode(cwd), cwd)",
            "bytes",
            "a text",
            "`utf8.encode(t)` gives the bytes of a text",
        ),
    ] {
        let told = ("bad_arguments", of(whole, given), hint.to_owned());
        assert_eq!(one(value), told, "{value}");
    }
    let (code, message, hint) = one("find({a: 1}, \"a\")");
    assert_eq!(
        (code, &*message, &*hint),
        (
            "bad_arguments",
            "`x` of `find` takes a text, bytes or a list, and this is a record",
            crate::functions::FIELDS_HAVE_NO_PLACE
        )
    );
    for value in [
        "find(cwd, cwd)",
        "find(cwd, front.a)",
        "find(front.a, 10)",
        "find([cwd, 10], [1]) + find([1], cwd, 1)",
        // Where it may be a list, any value may stand in it.
        "find(if len(cwd) > 3 then cwd else [1], 2)",
    ] {
        assert_eq!(of_value(value), [""; 0], "{value}");
    }
    assert_eq!(of_value("upper(find(cwd, \"/\"))").len(), 1);
}

/// What `clamp` is given has one kind, with an `int` and a `num` together as numbers, and
/// so has what it gives.
#[test]
fn a_value_and_its_ends_are_of_one_kind() {
    for (value, told) in [
        (
            "clamp(1, 0, \"a\")",
            "1:21 bad_arguments `high` of `clamp` is a text, and `x` is an int, which have no order with one another",
        ),
        (
            "clamp(1s, 0, 10)",
            "1:19 bad_arguments `low` of `clamp` is an int, and `x` is a duration, which have no order with one another",
        ),
        (
            "clamp([1], 0, 10)",
            "1:15 bad_arguments `x` of `clamp` takes a number, a duration, a time or a text, and this is a list",
        ),
        // The ends are told of by themselves only where the value could be right.
        (
            "clamp(tags, 0, \"a\")",
            "1:15 bad_arguments `x` of `clamp` takes a number, a duration, a time or a text, and this is a list",
        ),
        // Of `x` nothing is known, and the ends are held to each other.
        (
            "clamp(front.a, 0, \"a\")",
            "1:27 bad_arguments `high` of `clamp` is a text, and `low` is an int, which have no order with one another",
        ),
    ] {
        assert_eq!(of_value(value), [told], "{value}");
    }
    // What it gives, by what may be done with it.
    for (value, whole) in [
        ("clamp(len(cwd), 0, 10)", true),
        ("clamp(len(cwd), 0, 10.0)", false),
        ("clamp(2.5, 0, 10)", false),
    ] {
        let told = of_value(&format!("bit.not({value})"));
        assert_eq!(told.is_empty(), whole, "{value}: {told:?}");
    }
    assert_eq!(of_value("upper(clamp(cwd, \"a\", \"b\"))"), [""; 0]);
    assert_eq!(
        of_value("upper(clamp(len(cwd), 0, 9))"),
        ["1:15 bad_arguments `t` of `upper` takes a text, and this is an int"]
    );
    // What is only `none` is left to the run.
    assert_eq!(found("let n = none\nlet a = clamp(n, 0, 1)\n"), [""; 0]);
    assert_eq!(of_value("clamp(front.a, front.b, front.c) + 1"), [""; 0]);
}

/// With `digits` and with `whole`, `text` takes a number, and `digits` goes with no
/// `base`. What `pad` is not made for is told with what does it.
#[test]
fn what_text_and_pad_take_is_told_when_the_file_is_read() {
    assert_eq!(
        found(
            "let a = text(cwd, digits=2)\nlet b = text(tags == [], whole=len(cwd))\nlet c = text(size, len(cwd), digits=2)\n"
        ),
        [
            "1:14 bad_arguments `text` with `digits` takes a number as `x`, and this is a text",
            "2:14 bad_arguments `text` with `whole` takes a number as `x`, and this is a bool",
            "3:37 bad_arguments `text` takes no `digits` with a `base`: `digits` are those after the point of a number in tens, and an int in a `base` has none",
        ]
    );
    for value in [
        "text(size, digits=2)",
        "text(len(cwd), 16, whole=2)",
        "text(2.5, digits=2, whole=2)",
        "text(cwd, digits=none)",
        "text(10, none, digits=2)",
        "text(10, 16, digits=none)",
        "pad(cwd, 3, left=1 < 2)",
        "pad(cwd, 3, none)",
    ] {
        assert_eq!(of_value(value), [""; 0], "{value}");
    }
    // A `base` that may be `none` may be as one that is left out.
    let own = "fn f(x, base) = text(x, base, digits=2)\nfn g(x, n) = text(x, 16, digits=n)\n";
    assert_eq!(found(own), [""; 0]);
    let own = "fn f(x, base: int) = text(x, base, digits=2)\n";
    assert_eq!(found(own).len(), 1);
    // A value that is written, and one that is computed.
    for left in ["\"0\"", "lower(\"A\")", "0"] {
        let all = findings(&format!("let a = pad(cwd, 3, {left})\n"));
        assert_eq!(all.len(), 1, "{all:?}");
        assert_eq!(all[0].code, Code::BadArguments);
        let hint = all[0].hint.as_deref().expect("a hint");
        assert!(hint.contains("`text(n, whole=3)`"), "{hint}");
    }
}

/// A record that is built goes through a list, and its keys are texts. What it gives is
/// a record, with fields that are not known.
#[test]
fn a_record_that_is_built_is_looked_through() {
    assert_eq!(
        found(
            "let a = {(len(t)): t for t in tags}\nlet b = {(t): 1 for t in cwd}\nlet c = {(t): 1 for t in tags take \"2\"}\nlet d = {(t): t.x for t in split(cwd, \"/\")}\n"
        ),
        [
            "1:11 bad_kind a key in round brackets is a text, and this is an int",
            "2:26 bad_kind a record that is built goes through a list, and this is a text",
            "3:36 bad_kind `take` takes an int, and this is a text",
            "4:15 bad_kind a record has fields by their names, and a list, a text and bytes have places by whole numbers: a text was asked for a text",
        ]
    );
    // What stands inside the key is looked at as well.
    let all = of_value("{(lower(t) + 1): 1 for t in split(cwd, \"/\")}");
    assert_eq!(all.len(), 1, "{all:?}");
    assert!(all[0].starts_with("1:11 bad_kind `+` takes"), "{all:?}");
    // Its kind shows in the text, as that of a record that is written.
    assert_eq!(
        of_value("upper({(t): 1 for t in tags})"),
        ["1:15 bad_arguments `t` of `upper` takes a text, and this is a record"]
    );
    assert_eq!(of_value("{(t): len(t) for t in tags}.a + 1"), [""; 0]);
}

/// The brackets of a list that `min` and `max` are not given.
#[test]
fn values_without_the_brackets_of_a_list_are_told_once() {
    let of = |value: &str| {
        let source = format!(
            "action a(n: int, xs: list, r: record) {{\n  let m = 5\n  return {value}\n}}\n"
        );
        let found = findings(&source);
        let shown = found.iter().map(|one| {
            let fixed = one.fixed(&source);
            let line = fixed.as_ref().and_then(|text| text.lines().nth(2));
            let line = line.map(|line| line.trim_start_matches("  return ").to_owned());
            (one.message.clone(), line)
        });
        shown.collect::<Vec<_>>()
    };
    let apart = |function: &str| {
        format!("`{function}` takes a list, and its values are written without square brackets")
    };
    for (value, function, fixed) in [
        ("min(3, 5)", "min", "min([3, 5])"),
        ("max(n, m)", "max", "max([n, m])"),
        ("max(m, 5)", "max", "max([m, 5])"),
        ("max(len(xs), 5) + 1", "max", "max([len(xs), 5]) + 1"),
        ("min(\"a\", \"b\")", "min", "min([\"a\", \"b\"])"),
        ("min(r.a, r.b, 3)", "min", "min([r.a, r.b, 3])"),
    ] {
        let one = [(apart(function), Some(fixed.to_owned()))];
        assert_eq!(of(value), one, "{value}");
        assert_eq!(of(fixed), [], "{fixed}");
    }
    // The first may be a list: the hint tells what is meant, and nothing is put in.
    for value in ["min(r.a, 5)", "min(xs, 5)", "max(xs, n)"] {
        assert_eq!(of(value), [(apart(&value[..3]), None)], "{value}");
    }
    for value in [
        "min(xs)",
        "min(xs, \"a\")",
        "max(xs, by=\"a\")",
        "max(xs, by=x => x.a)",
        "min([n, 5])",
    ] {
        assert_eq!(of(value), [], "{value}");
    }
    // One that is written with its name is told as it was.
    let named = of("max(xs, by=5)");
    assert!(named[0].0.starts_with("`by` of `max` takes"), "{named:?}");
}

/// Whether an argument has its name is known from the reading of the call, whatever stands
/// between the two.
#[test]
fn values_without_brackets_are_told_with_a_comment_between_them() {
    let told = |values: &str| {
        let found = findings(&format!("fn f(n) = min({values})\n"));
        let said: Vec<_> = found.iter().map(|one| one.message.clone()).collect();
        said.join("; ").contains("without square brackets")
    };
    for values in ["n, 5", "n,\n  5", "n, # the least\n  5", "n + 1, 5,"] {
        assert!(told(values), "{values:?}");
    }
    for values in [
        "n, by=5",
        "n, by=len(\"a\")",
        "list=n, by=len(\"a\")",
        "by=len(\"a\"), list=n",
    ] {
        assert!(!told(values), "{values:?}");
    }
}

/// The same where the kinds of the values are not looked at: beside another error, and in
/// a file whose used files nobody hands over. What the text itself says is told there.
#[test]
fn values_without_brackets_are_told_beside_another_error() {
    let told = |found: &[Finding], source: &str| {
        let min = found.iter().filter(|one| one.message.starts_with("`min`"));
        let fixed = min.map(|one| {
            let fixed = one.fixed(source)?;
            Some(fixed.split_once("min(")?.1.split_once(")\n")?.0.to_owned())
        });
        fixed.collect::<Vec<_>>()
    };
    for (values, fix) in [
        ("1, 2", Some("[1, 2]")),
        ("\"a\", \"b\"", Some("[\"a\", \"b\"]")),
        ("1, n", Some("[1, n]")),
        ("[1], 2", None),
        ("n, 5", None),
    ] {
        let want = [fix.map(str::to_owned)];
        for head in ["let a = ", "fn f(n) = ", "keep k = "] {
            if values.contains('n') && !head.starts_with("fn") {
                continue;
            }
            let source = format!("{head}min({values})\naction b() {{ return nope }}\n");
            let found = findings(&source);
            assert_eq!(found.len(), 2, "{source}: {found:?}");
            assert_eq!(told(&found, &source), want, "{source}");
        }
        let source = format!("use \"lib.cotl\" as lib\nfn f(n) = min({values})\n");
        let found = crate::check(&source, &host());
        assert_eq!(told(&found, &source), want, "{source}: {found:?}");
        // Where they are looked at, it is told once.
        let found = findings(&source);
        assert_eq!(told(&found, &source).len(), 1, "{source}: {found:?}");
    }
    // Neither of the two says its kind, and one that is right says nothing.
    for values in ["n, n", "xs, \"a\"", "[1, 2]"] {
        let source = format!("fn f(n, xs) = min({values})\naction b() {{ return nope }}\n");
        assert_eq!(findings(&source).len(), 1, "{source}");
    }
}

#[test]
fn a_parameter_without_a_type_says_how_it_gets_one() {
    let source =
        "action _go(what) { say what }\naction a() {\n  let rig = {seat: 1}\n  _go rig\n}\n";
    let found = findings(source);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        found[0].message,
        "`what` is a text, since the head names no type for it, and is given a record on line 4"
    );
    let typed = found[0].fixed(source).expect("a fix");
    assert_eq!(typed, source.replace("what)", "what: record)"));
    // Where another use gives a text, each is told by itself, and so is one whose head
    // names the type, without a word on how to name it.
    let both = source.replace("  _go rig\n", "  _go rig\n  _go text(1)\n");
    let found = findings(&both);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        found[0].hint.as_deref(),
        Some(
            "a parameter of an action that names no type is a text: `what: record` in the head of `_go` takes a record"
        )
    );
    let source = source.replace("what)", "what: text)");
    let found = findings(&source);
    assert_eq!((found[0].start.line, found[0].hint.as_deref()), (4, None));
}

#[test]
fn an_operation_of_two_kinds_that_do_not_go_together_is_told() {
    assert_eq!(
        of_value("1 + \"x\""),
        [
            "1:9 bad_kind `+` takes two numbers, two texts, two lists or bytes on both sides, or a time or a duration and a duration: these are an int and a text"
        ]
    );
    assert_eq!(
        of_value("\"a\" < 1"),
        [
            "1:9 bad_kind two numbers, two texts, two durations or two times have an order: these are a text and an int"
        ]
    );
    for (value, says) in [
        ("cwd - 1", "`-` takes"),
        ("cwd * 3", "`*` takes"),
        ("tags / 2", "`/` takes"),
        ("3s % 2", "`%` takes"),
        ("3s < 4", "have an order"),
        ("1 in cwd", "`in` asks"),
        ("cwd in 3", "`in` asks"),
        ("tags starts cwd", "`starts` takes"),
        ("cwd ends 1", "`ends` takes"),
        ("tags matches \"a*\"", "`matches` takes a text on its left"),
        ("tags matches re\"a\"", "`matches` takes a text on its left"),
        (
            "cwd matches len(cwd)",
            "a text with stars or a pattern on its right",
        ),
        ("-cwd", "`-` before a value"),
        ("tags.length", "a record has fields by their names"),
        ("size.first", "a record has fields by their names"),
        ("tags[\"a\"]", "a record has fields by their names"),
        ("front[0]", "a record has fields by their names"),
        ("(3)[0]", "a record has fields by their names"),
        (
            "f\"{tags}\"",
            "a text with values takes none that is not written as text",
        ),
        (
            "f\"{ {a: 1} }\"",
            "a text with values takes none that is not written as text",
        ),
        ("{(len(cwd)): 1}", "a key in round brackets is a text"),
        (
            "[x for x in front]",
            "a list that is built goes through a list",
        ),
        ("[x for x in tags take cwd]", "`take` takes an int"),
        (
            "any x in cwd where x == \"a\"",
            "a search goes through a list",
        ),
        ("first x in 3 where x > 1", "a search goes through a list"),
    ] {
        let found = of_value(value);
        assert_eq!(found.len(), 1, "{value}: {found:?}");
        assert!(
            found[0].contains(" bad_kind ") && found[0].contains(says),
            "{value}: {found:?}"
        );
    }
    let hint = |value: &str| findings(&format!("let a = {value}\n"))[0].hint.clone();
    assert!(hint("tags.length").unwrap().starts_with("`len(x)` gives"));
    assert_eq!(hint("tags.first"), None);
    assert!(
        hint("cwd + 1")
            .unwrap()
            .contains("writes a value into a text")
    );
}

#[test]
fn a_step_that_is_given_a_wrong_kind_is_told() {
    for (step, says) in [
        ("wait 5", "`wait` takes a duration, and this is an int"),
        ("wait \"5s\"", "`wait` takes a duration, and this is a text"),
        (
            "wait until cwd == \"x\" up to 3",
            "`up to` takes a duration, and this is an int",
        ),
        (
            "fail 3",
            "`fail` takes a text, or a record with `code` and `message`, and this is an int",
        ),
        (
            "for x in cwd { say x }",
            "a `for` goes through a list, and this is a text",
        ),
        (
            "for x in front { say \"x\" }",
            "a `for` goes through a list, and this is a record",
        ),
        (
            "for x in tags take \"2\" { say x }",
            "`take` takes an int, and this is a text",
        ),
        (
            "say cwd retry cwd",
            "`retry` takes an int, and this is a text",
        ),
        (
            "say cwd retry 3 wait 2",
            "`wait` after `retry` takes a duration, and this is an int",
        ),
        (
            "say x each x in cwd",
            "a call for each element goes through a list, and this is a text",
        ),
        (
            "say x each x in tags concurrent cwd",
            "`concurrent` takes an int, and this is a text",
        ),
        (
            "say x each x in tags parallel 1.5",
            "`parallel` takes an int, and this is a num",
        ),
        ("let n = 1; set n += \"x\"", "`+` takes two numbers"),
        ("let n = 1; set n[0] = 2", "`set` changes a field"),
        ("let xs = [1]; set xs[\"a\"] = 2", "`set` changes a field"),
    ] {
        let found = of_steps(&format!("  {step}"));
        assert_eq!(found.len(), 1, "{step}: {found:?}");
        assert!(
            found[0].contains(" bad_kind ") && found[0].contains(says),
            "{step}: {found:?}"
        );
    }
    // A kept value may have any kind, and no kind takes these. The words name the one
    // value of which something is known.
    for (step, says) in [
        (
            "set kept[true] = 1",
            "by its place: one of the two is a bool",
        ),
        (
            "set kept[0][1.5] = 1",
            "by its place: one of the two is a num",
        ),
        (
            "set kept += {a: 1}",
            "a duration: one of the two is a record",
        ),
        (
            "set kept[0] += cwd == \"x\"",
            "a duration: one of the two is a bool",
        ),
    ] {
        let source = format!("keep kept = none\naction a() {{\n  {step}\n}}\n");
        let found = found(&source);
        assert_eq!(found.len(), 1, "{step}: {found:?}");
        assert!(
            found[0].starts_with("3:3 bad_kind ") && found[0].ends_with(says),
            "{step}: {found:?}"
        );
    }
    // The condition is computed in several places, and is told of once.
    let twice = found("on came held 5s every 1m mode single when cwd > 1 { say \"x\" }\n");
    assert_eq!(twice.len(), 1, "{twice:?}");
}

#[test]
fn what_is_known_goes_on_through_names() {
    // Through the elements of a list, of a stream, and of what a pack says of its own.
    for steps in [
        "for l in lines(cwd) { say text(l + 1) }",
        "for l in file.lines(cwd) { say text(l + 1) }",
        "for n in range(3) { say n }",
        "for t in sort(tags) { say text(t - 1) }",
        "for t in random.order(tags, 1) { say text(t - 1) }",
        "for n in random.numbers(3, 9, 1) { say upper(n) }",
        "for x in [1, 2] { say upper(x) }",
        "for x in [n * 2 for n in range(3)] { say upper(x) }",
        "for one in front.args { say one.n }",
        "say upper(front.pid)",
        "say text(split(cwd)[0] * 2)",
        "let n = first x in range(9) where x > 3; say n",
        "say n each n in range(3)",
        // Through what an action gave.
        "run [\"ls\"] as r; say r.code",
        "run [\"ls\"] as r; say r",
        "run [\"ls\"] as r else pass; say r",
        "run [\"ls\"] as r; for l in r.out { say l }",
        "run [x] each x in tags as all; say all",
        "run [\"ls\"] else { say failed }",
        // Through what is written to a name, above the line and below it.
        "let n = 0; for x in tags { say n; set n = 2 }",
        "let n = 0; set n += 1.5; say n",
    ] {
        let found = of_steps(&format!("  {steps}"));
        assert_eq!(found.len(), 1, "{steps}: {found:?}");
    }
    // Through functions and actions of the file, in whatever order they stand.
    for source in [
        "let a = upper(f(1))\nfn f(n: int) = g(n)\nfn g(n: int) = n + 1\n",
        "fn f(n: int) {\n  if n > 0 { return n }\n  return f(n + 1)\n}\nlet a = f\"{f(1).name}\"\n",
        "action b() {\n  _c as n\n  say n\n}\naction _c() { return 3 }\n",
        "action b() {\n  _c as n\n  say n\n}\naction _c() {\n  if cwd == \"x\" { return 3 }\n}\n",
    ] {
        let found = found(source);
        assert_eq!(found.len(), 1, "{source}: {found:?}");
    }
    // Through a file that is used.
    for source in [
        "use \"lib.cotl\" as lib\nlet a = upper(lib.size)\n",
        "use \"lib.cotl\" as lib\nlet a = lib.names.length\n",
        "use \"lib.cotl\" as lib\nlet a = lib.half(cwd)\n",
        "use \"lib.cotl\" as lib\nlet a = upper(lib.half(3))\n",
        "use \"lib.cotl\" as lib\nlet a = lib.label(3) + 1\n",
        "use \"lib.cotl\" as lib\naction b() { lib.tell lib.names }\n",
        "use \"lib.cotl\" as lib\naction b() {\n  lib.count as n\n  say n\n}\n",
    ] {
        let found = found(source);
        assert_eq!(found.len(), 1, "{source}: {found:?}");
    }
}

/// Each of these may go well, or fails for `none` alone, and nothing is told of it.
/// A parameter of type `words` takes a list whose elements are texts. An element that
/// is written is told where it stands, and a list that a name holds where it is given.
#[test]
fn a_list_for_words_has_texts_alone() {
    let given = |steps: &str| {
        found(&format!(
            "action to(args: words = []) {{ run args }}\nfn n(args: words) = len(args)\naction a(any: record = {{}}) {{\n{steps}\n}}\n"
        ))
    };
    for (steps, wanted) in [
        (
            "to [1]",
            "4:5 bad_arguments an element of `args` of `to` takes a text, and this is an int",
        ),
        (
            "to [\"a\", 5m]",
            "4:10 bad_arguments an element of `args` of `to` takes a text, and this is a duration",
        ),
        (
            "to \"a\"",
            "4:4 bad_arguments `args` of `to` takes a list, and this is a text",
        ),
        (
            "let xs = [1, 2]; to xs",
            "4:21 bad_arguments an element of `args` of `to` takes a text, and one of this list is an int",
        ),
        (
            "to range(3)",
            "4:4 bad_arguments an element of `args` of `to` takes a text, and one of this list is an int",
        ),
        (
            "to [n * 2 for n in range(3)]",
            "4:4 bad_arguments an element of `args` of `to` takes a text, and one of this list is an int",
        ),
        (
            "say text(n([{a: 1} for t in tags]))",
            "4:12 bad_arguments an element of `args` of `n` takes a text, and one of this list is a record",
        ),
        (
            "to front.args",
            "4:4 bad_arguments an element of `args` of `to` takes a text, and one of this list is a record",
        ),
        // One element that the list has for certain, among others that fit.
        (
            "let xs = [1, \"a\"]; to xs",
            "4:23 bad_arguments an element of `args` of `to` takes a text, and one of this list is an int",
        ),
        (
            "let xs = [\"a\", any.b, tags]\nto xs",
            "5:4 bad_arguments an element of `args` of `to` takes a text, and one of this list is a list (from line 4)",
        ),
        (
            "to [\"a\", 5] + tags",
            "4:4 bad_arguments an element of `args` of `to` takes a text, and one of this list is an int",
        ),
        (
            "let xs = [\"a\", 5]; let ys = tags + reverse(xs); to sort(ys)",
            "4:52 bad_arguments an element of `args` of `to` takes a text, and one of this list is an int",
        ),
        (
            "let xs = [\"a\", 5]; to random.order(xs, 1)",
            "4:23 bad_arguments an element of `args` of `to` takes a text, and one of this list is an int",
        ),
        (
            "say join([[1], \"a\"], \",\")",
            "4:10 bad_arguments `join` writes each element of its list as text, and one of this list is a list",
        ),
        (
            "say join([x\"61\", x\"62\"], \",\")",
            "4:10 bad_arguments `join` writes each element of its list as text, and one of this list is bytes",
        ),
        (
            "say hex.encode(join([x\"61\", \"b\"], x\"\"))",
            "4:21 bad_arguments `join` with bytes as its `sep` takes bytes in its list, and one of this list is a text",
        ),
        (
            "say path.join([\"a\", 1])",
            "4:15 bad_arguments an element of `p` of `path.join` takes a text, and one of this list is an int",
        ),
        (
            "let bad = [\"a\", 1]; say json.text(without({a: 1}, bad))",
            "4:51 bad_arguments an element of `names` of `without` takes a text, and one of this list is an int",
        ),
        (
            "say text(sum([1, \"2\", 3.5]))",
            "4:14 bad_arguments `sum` adds numbers, and one of this list is a text",
        ),
        (
            "say csv.text([{a: 1}, 2])",
            "4:14 bad_arguments `csv.text` writes a list of records or a list of lists, and one of this list is an int",
        ),
        (
            "say join(csv.rows(\"a\"))",
            "4:10 bad_arguments `join` writes each element of its list as text, and one of this list is a list",
        ),
        (
            "say path.join(csv.parse(\"a\"))",
            "4:15 bad_arguments an element of `p` of `path.join` takes a text, and one of this list is a record",
        ),
    ] {
        assert_eq!(given(steps), [wanted], "{steps}");
    }
    // An action, a fact and an answer of a pack take their lists so too.
    for (steps, wanted) in [
        (
            "let cmd = [\"a\", [\"b\"]]\nrun cmd",
            "5:5 bad_arguments an element of `command` of `run` takes a text, and one of this list is a list (from line 4)",
        ),
        (
            "run unique([1, 2])",
            "4:5 bad_arguments an element of `command` of `run` takes a text, and one of this list is an int",
        ),
        (
            "run [n for n in range(3)]",
            "4:5 bad_arguments an element of `command` of `run` takes a text, and one of this list is an int",
        ),
        (
            "say text(known([\"a\"] + [true]))",
            "4:16 bad_arguments an element of `names` of `known` takes a text, and one of this list is a bool",
        ),
    ] {
        assert_eq!(given(steps), [wanted], "{steps}");
    }
    assert_eq!(
        found("let codes = [1, \"2\"]\non came => deny(\"no\", codes=codes)\n"),
        [
            "2:29 bad_arguments an element of `codes` of the answer `deny` takes an int, and one of this list is a text (from line 1)"
        ]
    );
    // What may be a text, and a list with nothing in it, are given.
    for steps in [
        "to",
        "to []",
        "let xs = []; to xs",
        "let xs = [none]; to xs",
        "let xs = []; set xs += [\"a\"]; to xs",
        "to tags",
        "to shell.words(\"a b\")",
        "to [any.a, \"b\"]",
        "to any.list",
        "run [\"a\", since, any.b, maybe]",
        "let cmd = [\"a\", 1]; run [text(word) for word in cmd]",
        "let xs = [1, \"a\"]; set xs = tags; to xs",
        "let xs = [1, \"a\"]; set xs[0] = \"b\"; to xs",
        "to slice([\"a\", 1], 0, 1)",
        // `unique` may leave out the one that does not fit.
        "let xs = unique([\"a\", 1], by=x => 0); to xs",
        "to unique([\"a\", 1])",
        "to if any.a then [\"a\", 1] else tags",
        "let xs = [\"a\", 1]; to [text(x) for x in xs]",
        "say join([1, 5m, true, \"a\"], \",\") + path.join(\"a\", \"b\") + path.join([])",
        "say text(sum([])) + text(sum([1, any.b]))",
        "to [text(n) for n in range(3)]",
        "say text(n(split(\"a b\")))",
    ] {
        assert_eq!(given(steps), [""; 0], "{steps}");
    }
    // Inside, each element is known to be a text.
    assert_eq!(
        found("action a(args: words) {\n  for one in args { say one - 1 }\n}\n"),
        [
            "2:25 bad_kind `-` takes two numbers, two times, or a time or a duration and a duration: these are a text and an int"
        ]
    );
    assert_eq!(found("action a(args: words = [1]) { run args }\n").len(), 1);
    assert_eq!(
        found("action a(args: words = none) { run args ?? [] }\n"),
        [""; 0]
    );
    // No other type of a parameter says anything of the elements.
    assert_eq!(found("action a(args: list = [1]) { run args }\n"), [""; 0]);
}

#[test]
fn what_is_not_certain_is_passed() {
    for steps in [
        // `none` is no reason: `??` stands behind it for just that.
        "let x = none; say upper(x) ?? \"-\"",
        "say f\"{none ?? cwd}\"",
        "let x = none; say f\"{x}\" ?? \"-\"",
        "let x = none; wait x",
        "say cwd title=maybe",
        "let n = first x in range(9) where x > 3; say \"x\" title=none",
        // A value that may be of a kind that is taken.
        "let n = if cwd == \"x\" then 1 else \"a\"; say n; say text(n + 1)",
        "let n = 0; set n = \"a\"; say n; say text(n * 2)",
        "let xs = [1, \"a\"]; for x in xs { say x }",
        "let xs = [1]; set xs[0] = \"a\"; for x in xs { say x }",
        "let xs = [1]; set xs += [\"a\"]; say xs[1]",
        "let xs = []; for x in xs { say x + 1 }",
        "say unsaid; say text(unsaid + 1); for x in unsaid { say x.name }",
        "say any.name; say any[given]",
        "say front.unnamed",
        "say text(size + 3); say text(size + 3s)",
        // A number of a pack may be a duration, and a text a time.
        "wait size",
        "say text(since - 3s); say since; say text(since.year + 1)",
        "say cwd times=3s",
        // What takes every kind.
        "say text(3 == \"a\"); if tags { say \"x\" }; say text(not tags); say text(1 in unsaid)",
        "say text(cwd in front); say text(3 in front)",
        // What is never reached has no kind.
        "quit as q; say q + 1",
        "say kind(tags); say text(bool(front)); say json.text(front)",
        "run [\"ls\"] as r else { return none }; say r.out",
        "wait until cwd == \"x\" up to 3s else { say failed.message }",
    ] {
        let found = of_steps(&format!("  {steps}"));
        assert_eq!(found, Vec::<String>::new(), "{steps}");
    }
    for source in [
        // A parameter of a function that names no type takes any value.
        "fn f(x) = if kind(x) == \"list\" then len(x) else x + 1\nlet a = f(1) + f([1])\n",
        // An earlier form of the file may have written what is kept.
        "keep n = 0\naction b() { say n }\n",
        "keep n = 0\naction b() {\n  set n = \"x\"\n  set n += 1\n  set n[0] = 1\n  set n[\"a\"][cwd] += cwd\n  set n += none\n}\n",
        // A function that only uses itself gives nothing.
        "fn f(n) = f(n + 1)\nlet a = upper(f(1))\n",
        "on came when event.n > \"a\" => deny(event.why)\n",
        "action b() {\n  _c as n\n  say n\n}\naction _c() {\n  if cwd == \"x\" { return 3 } else { return cwd }\n}\n",
        "use \"lib.cotl\" as lib\nlet a = lib.label(lib.size) + cwd\n",
    ] {
        assert_eq!(found(source), Vec::<String>::new(), "{source}");
    }
}

#[test]
fn what_stands_around_a_use_does_not_change_what_is_told() {
    assert_eq!(of_steps("  if 1 == 2 { say len(cwd) }").len(), 1);
    assert_eq!(of_steps("  say len(cwd) else pass").len(), 1);
    assert_eq!(of_value("if true then 1 else upper(1 + 1)").len(), 1);
    // One mistake is told once, and what follows from it is not told as well.
    assert_eq!(of_value("upper(cwd - 1)").len(), 1);
    assert_eq!(of_steps("  for x in cwd { say x + 1 }").len(), 1);
}

/// Without the files that a file uses, what they do to its values is not known: such a
/// file is looked at where a host hands them over, and nowhere else.
#[test]
fn a_file_is_looked_at_with_the_files_that_it_uses() {
    let uses = "use \"lib.cotl\" as lib\nlet a = 1 + cwd\n";
    assert_eq!(crate::check(uses, &host()), []);
    assert_eq!(found(uses).len(), 1);
    assert_eq!(crate::check("let a = 1 + cwd\n", &host()).len(), 1);
}

/// A chain of functions is worked out in time in proportion to it, whichever end is
/// written first. Going through the file until nothing changes took a round for each
/// link: 8,000 links took seconds, and these would take minutes.
#[test]
fn a_long_chain_is_worked_out_in_proportion_to_it() {
    use std::fmt::Write as _;
    const LINKS: usize = 40_000;
    let (mut down, mut up) = (String::new(), String::from("fn a0() = 1\n"));
    for at in 0..LINKS {
        let _ = writeln!(down, "fn a{at}() = a{}()", at + 1);
        let _ = writeln!(up, "fn a{}() = a{at}()", at + 1);
    }
    let _ = writeln!(down, "fn a{LINKS}() = 1\nlet x = upper(a0())");
    let _ = writeln!(up, "let x = upper(a{LINKS}())");
    for source in [down, up] {
        let found = found(&source);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("takes a text, and this is an int"));
    }
}

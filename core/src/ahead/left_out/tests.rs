use crate::examples::try_named;
use crate::failure::{Failure, FailureCode, Work};
use crate::functions::{FUNCTIONS, Takes};
use crate::value::Kind;
use crate::{
    Ahead, Files, Finding, Host, Limits, Pack, Place, Record, UseError, Used, Value, check, load,
};

struct NoFiles;

impl Files for NoFiles {
    fn used(&mut self, _: &str, _: &str) -> Result<Used, UseError> {
        Err("no file is there".into())
    }
}

const PACK: &str = r#"{"pack": "p",
  "facts": [
    {"name": "read", "type": {"type": "string"},
     "params": {"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}},
    {"name": "seen", "type": {"type": "boolean"},
     "params": {"type": "object", "properties": {"path": {"type": "string"}}}},
    {"name": "rows", "stream": true, "type": {"type": "string"},
     "params": {"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}}
  ],
  "actions": [
    {"name": "say", "main": "text",
     "params": {"type": "object", "required": ["text"], "properties": {
       "text": {"type": "string"}, "title": {"type": "string"}, "tone": {"type": ["string", "null"]}}}},
    {"name": "give", "main": "value",
     "params": {"type": "object", "required": ["value"], "properties": {"value": {}}}},
    {"name": "run", "main": "command",
     "params": {"type": "object", "required": ["command"], "properties": {
       "command": {"type": "array", "items": {"type": "string"}}}}},
    {"name": "note", "main": "of",
     "params": {"type": "object", "required": ["of"], "properties": {
       "of": {"type": "object", "properties": {
         "name": {"type": "string"}, "tags": {"type": "array", "items": {"type": "string"}}}}}}}
  ]
}"#;

/// What the actions of the tests may use, beside the pack.
const REST: &str = "
fn shout(t: text) = upper(t)
fn same(v) = v
fn any_of(v: any) = v
fn perhaps(t: text = none) = t ?? \"-\"
action _text(t) { say t }
action _count(n: int) { give n }
action _perhaps(t = none) { if t != none { say t } }
action _any(v: any) { give v }
action _fails() { fail \"it does\" }
";

fn host() -> Host {
    let place = r#"{"place": "p", "level": 3, "packs": ["p"]}"#;
    let packs = vec![Pack::from_json(PACK).unwrap()];
    Host::new(Place::from_json(place).unwrap(), packs).unwrap()
}

/// A file with an action `_a` of these steps, of which every argument may be left out.
fn file(steps: &str) -> String {
    let head = "x: text = none, n: int = none, xs: list = none, r: record = none, t: duration = none, v: any = none, b: bytes = none";
    format!("action _a({head}) {{\n{steps}\n}}\n{REST}")
}

/// What is found in such a file, each as its code and the text that it stands at.
fn found(steps: &str) -> Vec<String> {
    let source = file(steps);
    let shown = |of: Finding| {
        let (from, to) = of.bytes;
        format!("{} {}", of.code, &source[from as usize..to as usize])
    };
    check(&source, &host()).into_iter().map(shown).collect()
}

/// How a use of the action ends that is given nothing.
fn ended(steps: &str) -> Result<Value, Box<Failure>> {
    let (source, host) = (file(steps), host());
    let loaded = load("main.cotl", &source, &host, &mut NoFiles)
        .unwrap_or_else(|findings| panic!("{steps}: {findings:#?}"));
    let tried = try_named(&loaded, "_a", &Record::default(), &host, &Ahead(0));
    tried.expect("the action").ended
}

/// The places where `none` fails, one in each, with the name that is read there.
const FAILS: &[(&str, &str)] = &[
    // An argument of an action, of a function of the file and of the language.
    ("x", "say x"),
    ("x", "say \"a\" title=x"),
    ("x", "_text x"),
    ("n", "_count n"),
    ("x", "let a = shout(x)"),
    ("x", "let a = upper(x)"),
    ("xs", "let a = join(xs, \",\")"),
    // What is written at the use is held to the type as well.
    ("x", "run [\"tag\", x]"),
    ("x", "run [\"tag\"] + [x]"),
    ("x", "run if n == none then [x] else []"),
    ("x", "note {name: x}"),
    ("x", "note {tags: [\"a\", x]}"),
    ("x", "let a = join([\"a\", x], \",\")"),
    ("n", "let a = sum([1, n])"),
    // An operation.
    ("x", "let a = x + \"a\""),
    ("x", "let a = \"a\" + x"),
    ("n", "let a = n - 1"),
    ("n", "let a = 2 * n"),
    ("n", "let a = n / 2"),
    ("n", "let a = 5 % n"),
    ("n", "let a = -n"),
    ("n", "let a = n < 3"),
    ("n", "let a = 3 >= n"),
    ("xs", "let a = \"a\" in xs"),
    ("x", "let a = x in \"abc\""),
    ("b", "let a = b in x\"41\""),
    ("x", "let a = find(\"abc\", x)"),
    ("b", "let a = find(x\"41\", b)"),
    ("x", "let a = find(x, \"a\")"),
    ("b", "let a = b in (if 1 == 1 then \"a\" else x\"41\")"),
    ("b", "let a = x\"41\" in b"),
    ("x", "let a = x starts \"a\""),
    ("x", "let a = \"a\" ends x"),
    ("x", "let a = x matches \"a*\""),
    ("x", "let a = \"a\" matches x"),
    ("x", "let a = x matches re\"a\""),
    ("r", "let a = r.name"),
    ("r", "let a = r[\"name\"]"),
    ("n", "let a = [1][n]"),
    ("x", "let a = f\"to {x}\""),
    ("x", "let a = {(x): 1}"),
    ("x", "let a = re.find(x, re\"a\")"),
    ("x", "let a = re.replace(x, re\"a\", \"b\")"),
    ("x", "let a = re.replace(\"a\", re\"a\", x)"),
    (
        "x",
        "let a = re.replace(\"a\", re\"a\", \"b\", exactly=len(x))",
    ),
    (
        "x",
        "let a = re.replace(\"a\", re\"a\", m => \"b\", exactly=len(x))",
    ),
    // What goes through a list, and how far.
    ("xs", "for y in xs { say \"a\" }"),
    ("n", "for y in [1] take n { say \"a\" }"),
    ("x", "let a = (let b = upper(x); b)"),
    ("x", "let a = upper((let b = 1; x))"),
    ("xs", "let a = [y for y in xs]"),
    ("xs", "let a = {(y): 1 for y in xs}"),
    ("n", "let a = [y for y in [1] take n]"),
    ("xs", "let a = any y in xs where y"),
    ("xs", "say y each y in xs"),
    ("n", "say \"a\" each y in [1] take n"),
    ("n", "say \"a\" each y in [1] concurrent n"),
    // The steps.
    ("x", "let a = {}; set a[x] = 1"),
    ("n", "let a = 1; set a += n"),
    ("t", "wait t"),
    ("t", "wait until true up to t"),
    ("t", "wait until true up to t else pass"),
    ("x", "fail x"),
    ("n", "say \"a\" retry n"),
    // What the last part of a value gives is what the value gives.
    ("x", "let a = upper(if n == none then x else \"b\")"),
    ("x", "let z = none; let a = upper(z ?? x)"),
    ("x", "let a = upper(n == none and x)"),
    ("x", "let a = upper(n or x)"),
    // No `??` takes what an action or a function of a file holds its arguments to.
    ("x", "let a = shout(x) ?? \"-\""),
    // An `else` takes what fails before its step, and not in its own steps.
    ("x", "_fails else { say x }"),
    // The steps that were put off are done after the others, and the last is done first.
    ("x", "defer { if x != none { say x } }\nsay x"),
    (
        "x",
        "defer { if x != none { say x } }\ndefer { say x }\nsay \"a\"",
    ),
    // Another name was asked for.
    ("x", "if n != none { say \"a\" }; say x"),
];

/// The places where `none` is taken: the use goes well.
const TAKEN: &[&str] = &[
    "if x != none { say x }",
    "if x { say x }",
    "if x == none { return none }; say x",
    "if n == none or n > 3 { say \"a\" }",
    "while n { say \"a\" }",
    "say x ?? \"-\"",
    "say (x and upper(x)) or \"-\"",
    "let a = x",
    "let a = [x]",
    "for y in [1] where x != none { say x }",
    "let a = (let b = x; b ?? \"-\")",
    "let a = {name: x}",
    "let a = {name: x, of: [n]}",
    "let a = not x",
    "let a = x == \"a\"",
    "let a = x in [none]",
    "let a = find([none], x)",
    "let a = find(\"abc\", \"a\", n)",
    "let a = x in {a: 1}",
    "let a = b in [none]",
    "let a = kind(x)",
    "let a = json.text(x)",
    "let a = split(\"a b\", x)",
    "let a = [y for y in [1] where y != n]",
    "let a = [x for y in [1]]",
    "return x",
    // A parameter that takes `none` as well, and what no type is said of.
    "_perhaps x",
    "_any x",
    "let a = perhaps(x)",
    "let a = same(x)",
    "let a = any_of(x)",
    "give x",
    "give [x]",
    "say \"a\" tone=x",
    // A `??` takes what is not there, whatever stands in its first value.
    "say upper(x) ?? \"-\"",
    "say (x + \"a\") ?? \"-\"",
    "say f\"{x}\" ?? \"-\"",
    "say r.name ?? \"-\"",
    "let a = [y for y in xs] ?? []",
    "let a = (n > 3) ?? false",
    "let a = join([\"a\", x], \",\") ?? \"-\"",
    // The `else` of a step takes every failure of what is computed for it.
    "say x else pass",
    "say upper(x) else pass",
    "_text x else pass",
    "let a = 1; say shout(x) else pass",
    "run [\"tag\", x] else { say failed.message }",
    "say y each y in xs else pass",
    "say \"a\" retry n else pass",
    "wait until n > 3 up to 1s else pass",
];

/// What the checker tells of a place is what a use does there that leaves the argument
/// out: it fails where the warning stands, and goes well where there is none.
#[test]
fn what_is_told_is_what_fails() {
    let mut wrong = Vec::new();
    for (name, steps) in FAILS {
        let found = found(steps);
        if found != [format!("may_be_none {name}")] {
            wrong.push(format!("{steps}: {found:?}"));
            continue;
        }
        let fails = ended(steps).is_err_and(|failure| {
            matches!(
                failure.code,
                FailureCode::NotThere | FailureCode::BadArguments | FailureCode::WrongKind
            )
        });
        if !fails {
            wrong.push(format!("{steps}: goes well"));
        }
    }
    for steps in TAKEN {
        let found = found(steps);
        if !found.is_empty() {
            wrong.push(format!("{steps}: {found:?}"));
        } else if let Err(failure) = ended(steps) {
            wrong.push(format!("{steps}: {failure:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A place that the steps may not come to is told all the same.
#[test]
fn a_place_that_is_not_always_reached_is_told() {
    for steps in [
        "if n == 3 { say x }",
        "if n == 3 { say \"a\" } else if n == 4 { say x }",
        "while n == 3 { say x }",
        "for y in [] { say x }",
        "let a = n == 3 and upper(x)",
        "let a = [upper(x) for y in []]",
        "_fails else { say x }",
        "return none; say x",
        "let a = read(x)",
        "for row in rows(x) { say row }",
    ] {
        assert_eq!(found(steps), ["may_be_none x"], "{steps}");
    }
    assert_eq!(found("say \"a\" retry 2 wait t"), ["may_be_none t"]);
}

/// The first place decides: what stands behind it is not told, nor is it a second time.
#[test]
fn a_parameter_is_told_once_and_by_its_first_place() {
    for (steps, told) in [
        ("say x; say x; say upper(x)", &["may_be_none x"][..]),
        (
            "say x; for y in xs { say y }",
            &["may_be_none x", "may_be_none xs"],
        ),
        // What the file does once it has asked is not followed.
        ("if x == none { say \"a\" }; say upper(x)", &[]),
        ("let y = x; say y", &[]),
        ("say x else pass; say x", &[]),
        ("say upper(x) ?? \"-\"; say x", &[]),
        // With what a fact fails is its host's to say, and a `??` may take it.
        ("let a = read(x) ?? \"-\"", &[]),
        // An argument of a fact that may be left out is, with `none`.
        ("let a = seen(x)", &[]),
        // A value that does not fit either way has its error alone.
        ("say n", &["bad_arguments n"]),
        ("let a = upper(n)", &["bad_arguments n"]),
        ("let a = n + \"a\"", &["bad_kind n + \"a\""]),
    ] {
        assert_eq!(found(steps), told, "{steps}");
    }
}

/// Only a `none` that is written after `=` is looked at, in the head itself.
#[test]
fn only_a_none_that_is_written_in_the_head_is_told() {
    for (source, told) in [
        ("action a(x) { say x }\n", 0),
        ("action a(x = \"a\") { say x }\n", 0),
        ("action a(x = none) { say x }\n", 1),
        (
            "let nothing = none\naction _a(x: any = nothing) { let b = upper(x) }\n",
            0,
        ),
        ("fn f(x = none) = upper(x)\n", 1),
        (
            "fn f(x: text = none) {\n  let y = x + \"a\"\n  return y\n}\n",
            1,
        ),
        ("fn f(x: text = none, y: text = none) = x + y\n", 2),
        ("fn f(x = none) = 3\n", 0),
        ("fn f(x: list = none) = sort([1], by=(y => x[y]))\n", 1),
    ] {
        assert_eq!(check(source, &host()).len(), told, "{source}");
    }
}

#[test]
fn the_message_says_what_is_taken_and_the_hint_how_to_ask() {
    let of = |source: &str| {
        let mut found = check(source, &host());
        assert_eq!(found.len(), 1, "{found:?}");
        found.remove(0)
    };
    let asks = "`if x != none { … }` asks first, and `x ?? VALUE` gives a value in its place";
    let left_out = "`x` is `none` where a use leaves it out, and";
    for (steps, why, hint) in [
        ("say x", "`text` of `say` takes a text", asks.to_owned()),
        (
            "_text x",
            "`t` of `_text` takes a text",
            format!("`t` may be left out as well with `= none` in the head of `_text`; {asks}"),
        ),
        (
            "run [\"tag\", x]",
            "an element of `command` of `run` takes a text",
            asks.to_owned(),
        ),
        (
            "note {tags: [x]}",
            "an element of `tags` of `of` of `note` takes a text",
            asks.to_owned(),
        ),
        (
            "let a = trim(x)",
            "`t` of `trim` takes a text",
            asks.to_owned(),
        ),
        (
            "let a = f\"{x}\"",
            "a text with values takes none that is not written as text",
            asks.to_owned(),
        ),
    ] {
        let found = of(&format!(
            "action a(x = none) {{ {steps} }}\naction _text(t) {{ say t }}\n"
        ));
        assert_eq!(found.message, format!("{left_out} {why}"), "{steps}");
        assert_eq!(found.hint.as_deref(), Some(hint.as_str()), "{steps}");
        assert_eq!((found.fix, found.level), (None, crate::Level::Warning));
        let about = found.about.expect("what it is about");
        assert_eq!((about.name(), about.within()), (Some("x"), Some("a")));
    }
    let found = of("fn f(x: list = none) = [y for y in x]\n");
    assert_eq!(
        found.message,
        format!("{left_out} a list that is built goes through a list")
    );
    let hint =
        "`if x != none then … else …` asks first, and `x ?? VALUE` gives a value in its place";
    assert_eq!(found.hint.as_deref(), Some(hint));
}

/// A parameter of a function of the language that has no `none` among its kinds, and may
/// not be left out, fails with `not_there` where it is given `none`: the table of the
/// functions is what the checker reads.
#[test]
fn a_function_fails_with_none_as_its_table_says() {
    let sample = |kind: Kind| match kind {
        Kind::None => Value::None,
        Kind::Bool => Value::bool(true),
        Kind::Int => Value::Int(1),
        Kind::Num => Value::num(1.5).unwrap(),
        Kind::Duration => Value::Duration(crate::value::Duration(1_000_000)),
        Kind::Time => Value::Time(crate::value::Time(1_000_000)),
        Kind::Text => Value::text("a"),
        Kind::Bytes => Value::bytes([1]),
        Kind::List => Value::list(vec![Value::Int(1)]),
        Kind::Record => Value::Record(Record::default()),
    };
    let mut tried = 0;
    for function in FUNCTIONS {
        if function.params.iter().any(|of| of.takes == Takes::Pattern) {
            continue;
        }
        let given = function.params.iter().map(|param| match param.optional {
            true => Value::None,
            false => sample(param.kinds.kinds().next().expect("a kind")),
        });
        let given: Vec<Value> = given.collect();
        for (at, param) in function.params.iter().enumerate() {
            if param.optional || param.kinds.has(Kind::None) {
                continue;
            }
            let mut given = given.clone();
            given[at] = Value::None;
            let mut free = Work::new(None, Limits::default());
            let gave = function.call(&given, None, &Ahead(0), &mut free);
            let failure = gave.expect_err(function.name);
            assert_eq!(failure.code, FailureCode::NotThere, "{}", function.name);
            tried += 1;
        }
    }
    assert!(tried > 50, "{tried}");
}

/// A chain is as long as a file, and is gone along and not into.
#[test]
fn a_long_chain_is_gone_along() {
    const LINKS: usize = 50_000;
    let sum = "\"a\" + ".repeat(LINKS);
    let ands = "\"a\" and ".repeat(LINKS);
    let lets = "let y = 1\n".repeat(LINKS);
    for body in [
        format!("fn f(x: text = none) = {sum}x\n"),
        format!("fn f(x: text = none) = upper({ands}x)\n"),
        format!("fn f(x: text = none) {{\n{lets}return x + \"a\"\n}}\n"),
    ] {
        let found = check(&body, &host());
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].code.as_str(), "may_be_none");
    }
}

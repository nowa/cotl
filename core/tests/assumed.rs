//! What an example or an `--assume` gives for calls with certain arguments, and not for each
//! use of a name (RFC 0017, "The language: examples").

use std::time::{Duration, Instant};

use cotl_core::tools::{Assumed, name_and_value, try_action};
use cotl_core::{
    Ahead, Files, Finding, Host, Loaded, Pack, Place, Record, Tried, UseError, Used, Value, load,
};

const SHOP: &str = r#"{"pack": "shop",
  "facts": [
    {"name": "shop.open", "type": {"type": "boolean"}},
    {"name": "shop.price", "params": {"type": "object", "required": ["item"], "properties": {
      "item": {"type": "string"}, "count": {"type": "integer", "default": 1},
      "note": {"type": "string"}}}},
    {"name": "shop.rows", "stream": true, "params": {"type": "object", "required": ["of"],
      "properties": {"of": {"type": "string"}}}}],
  "actions": [
    {"name": "shop.buy", "main": "item", "params": {"type": "object", "required": ["item"],
      "properties": {"item": {"type": "string"}, "count": {"type": "integer", "default": 1},
        "rush": {"type": "boolean"}}}},
    {"name": "shop.send", "params": {"type": "object",
      "properties": {"to": {"type": "string"}, "what": {}}}}],
  "events": [{"name": "bell", "fields": {"type": "object", "properties": {}}}]}"#;

struct NoFiles;

impl Files for NoFiles {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Err(format!("no file `{path}`").into())
    }
}

fn host() -> Host {
    let place = r#"{"place": "counter", "level": 3, "packs": ["shop"]}"#;
    let packs = vec![Pack::from_json(SHOP).expect("the pack")];
    Host::new(Place::from_json(place).expect("the place"), packs).expect("the host")
}

fn loaded(source: &str, host: &Host) -> Loaded {
    load("shop.cotl", source, host, &mut NoFiles)
        .unwrap_or_else(|findings| panic!("{source}\n{findings:#?}"))
}

/// What is wrong with a file and with its examples: the messages.
fn wrong(source: &str) -> Vec<String> {
    let host = host();
    let findings = match load("shop.cotl", source, &host, &mut NoFiles) {
        Ok(loaded) => loaded.examples(source, &host, &Ahead(0)),
        Err(findings) => findings,
    };
    let said = |found: &Finding| format!("{}: {}", found.code.as_str(), found.message);
    findings.iter().map(said).collect()
}

/// A file whose examples hold.
fn holds(source: &str) {
    assert_eq!(wrong(source), Vec::<String>::new(), "{source}");
}

/// Two functions and an action, as the examples of most tests here use them.
const PRICES: &str = "fn total(a, b) = shop.price(a) + shop.price(b)
fn noted(item) = shop.price(item, note=\"n\")
fn several(item) = shop.price(item, 3)
";

/// A value is for each call whose arguments are those that are written. One that is not
/// written is not compared, and a use that leaves one out has its default.
#[test]
fn what_is_given_for_a_call_is_for_the_uses_that_fit() {
    for example in [
        "total(\"x\", \"y\") given {shop.price(\"x\"): 1, shop.price(\"y\"): 2} gives 3",
        // The name alone is for every other use, wherever it stands.
        "total(\"x\", \"y\") given {\"shop.price\": 5, shop.price(\"x\"): 1} gives 6",
        "total(\"x\", \"y\") given {shop.price(\"x\"): 1, shop: {price: 5}} gives 6",
        // By its place or by its name, and with white space of any kind.
        "several(\"x\") given {shop.price(\"x\", 3): 1, shop.price(\"x\", 4): 2} gives 1",
        "several(\"x\") given {shop . price( \"x\" , count = 3 ,\n): 1} gives 1",
        "several(\"x\") given {shop.price(count=3): 1} gives 1",
        // A use that leaves an argument out has its default, and `none` where it has none.
        "total(\"x\", \"x\") given {shop.price(\"x\", 1): 4, shop.price(\"x\", 2): 9} gives 8",
        "noted(\"x\") given {shop.price(note=\"n\"): 1, shop.price(note=\"m\"): 2} gives 1",
    ] {
        holds(&format!("{PRICES}example {example}\n"));
    }
}

/// An action of which the main argument stands first, one that has none, a stream, and the
/// condition of a rule.
#[test]
fn actions_streams_and_conditions_are_given_their_values_by_their_arguments() {
    holds(
        "action main(item) {
  shop.buy item as one
  shop.buy item count=2 as two
  shop.buy \"tea\" rush=true as tea
  shop.send to=\"me\" what=[one, two, tea]
  shop.send to=\"you\" as sent
  shop.send what=sent
}
example {
  item: \"x\",
  shop.buy(\"x\", count=1): \"first\",
  shop.buy(item=\"x\", count=2): \"second\",
  shop.buy(\"tea\", rush=true): \"green\",
  shop.send(to=\"you\"): \"gone\",
  \"shop.send\": \"nothing\",
}
  gives [
    \"shop.buy\",
    \"shop.buy\",
    \"shop.buy\",
    {\"shop.send\": {to: \"me\", what: [\"first\", \"second\", \"green\"]}},
    \"shop.send\",
    {\"shop.send\": {what: \"gone\"}},
  ]

action count() {
  let n = 0
  for row in shop.rows(\"a\") { set n += row }
  for row in shop.rows(\"b\") { set n += row * 100 }
  return n
}
example {shop.rows(\"a\"): [1, 2], shop.rows(\"b\"): [3]} gives 303

on bell when shop.price(\"x\") > shop.price(\"y\") { shop.buy \"y\" }
example {shop.price(\"x\"): 2, shop.price(\"y\"): 1} gives [\"shop.buy\"]
example {shop.price(\"x\"): 1, shop.price(\"y\"): 2} gives []
",
    );
}

/// A parameter that is written twice is no fact: a record has the later value, as before.
#[test]
fn a_parameter_that_stands_twice_has_the_later_value() {
    holds("action main(item) { return item }\nexample {item: \"a\", item: \"b\"} gives \"b\"\n");
}

/// What a call may not say, each with its sentence.
#[test]
fn a_call_for_which_something_is_given_is_held_to_what_it_calls() {
    let cases = [
        // What the text says by itself.
        (
            "{shop.price(a): 1}",
            "syntax: the arguments of a call for which something is given are written values",
        ),
        (
            "{shop.price(len(\"ab\")): 1}",
            "syntax: the arguments of a call for which something is given are written values",
        ),
        (
            "{shop.price(): 1}",
            "syntax: a call without arguments has no brackets: the name alone is for every call",
        ),
        // What the place says.
        ("{shop.cost(\"x\"): 1}", "no action and no fact"),
        (
            "{shop.open(1): true}",
            "the fact `shop.open` takes no arguments",
        ),
        (
            "{shop.price(item=\"x\"): 1}",
            "`item` of `shop.price` stands first, without its name",
        ),
        (
            "{shop.price(\"x\", size=1): 1}",
            "`shop.price` has no parameter `size`",
        ),
        (
            "{shop.price(\"x\", 1, \"n\", 2): 1}",
            "takes 3 arguments, and 4 are written",
        ),
        ("{shop.price(\"x\", count=1, count=2): 1}", "given twice"),
        (
            "{shop.price(count=1, \"x\"): 1}",
            "an argument of `shop.price` without its name after `count=`",
        ),
        ("{shop.price(3): 1}", "`item` of `shop.price`"),
        (
            "{shop.buy(\"x\", 2): 1}",
            "`shop.buy` is an action: only its first argument may stand without its name",
        ),
        (
            "{shop.send(\"me\"): 1}",
            "`shop.send` is an action that takes no argument without its name",
        ),
        // Two that could be one use, and one name that has two values.
        (
            "{shop.price(\"x\"): 1, shop.price(count=2): 2}",
            "`shop.price(\"x\")` and `shop.price(count=2)` may be one call",
        ),
        (
            "{shop.price(count=2): 1, shop.price(\"y\", 3): 2, shop.price(\"x\"): 3, shop.price(\"z\", 2): 4}",
            "may be one call",
        ),
        (
            "{shop.price(\"x\", 1): 1, shop.price(\"x\", count=1): 2}",
            "may be one call",
        ),
        (
            "{shop.price(\"x\"): 1, shop.price( \"x\"): 2}",
            "may be one call",
        ),
        // In whichever order the arguments are written.
        (
            "{shop.buy(count=2, item=\"x\"): 1, shop.buy(\"x\", count=2): 2}",
            "may be one call",
        ),
        (
            "{shop: {price: 1}, \"shop.price\": 2}",
            "`shop.price` is given twice",
        ),
        (
            "{shop.price(\"x\"): 1, shop.price(\"x\"): 2}",
            "`shop.price(\"x\")` is given twice",
        ),
        (
            "{\"shop.price\": 1, \"shop.price\": 2}",
            "`shop.price` is given twice",
        ),
    ];
    for (given, says) in cases {
        let source =
            format!("{PRICES}let a = \"x\"\nexample total(\"x\", \"y\") given {given} gives 1\n");
        let found = wrong(&source);
        assert!(
            found.first().is_some_and(|first| first.contains(says)),
            "{given}: {found:#?}"
        );
    }
    // A call stands only in what an example is given: elsewhere it is a name that is
    // computed, and lacks its brackets.
    for source in [
        "let a = {shop.price(\"x\"): 1}\n",
        "fn f(r) = r\nexample f({len(\"x\"): 1}) gives {}\n",
        "example {a: {len(\"x\"): 1}} gives {}\n",
    ] {
        let found = wrong(source);
        assert!(
            found[0].ends_with("a name that is computed stands in round brackets"),
            "{source}: {found:#?}"
        );
    }
}

/// A use that fits none of the calls ends what is worked out, and nothing in the file takes
/// that: no `??`, no `else`, no `retry`, and no deferred step is done.
#[test]
fn a_use_that_fits_no_call_ends_what_is_worked_out() {
    let found = wrong(&format!(
        "{PRICES}fn safe(a) = shop.price(a) ?? 0
example safe(\"y\") given {{shop.price(\"x\"): 1}} gives 0
"
    ));
    assert_eq!(
        found,
        [
            "bad_example: nothing is given for `shop.price(\"y\")`, only for `shop.price(\"x\")`: \
             `shop.price` alone gives a value for every other call"
        ]
    );
    let found = wrong(
        "action main() {
  defer { shop.send to=\"end\" }
  shop.buy \"y\" retry 3 else { shop.send to=\"other\" }
}
example {shop.buy(\"a\"): 1, shop.buy(\"b\"): 1, shop.buy(\"c\"): 1, shop.buy(\"d\"): 1}
  gives [\"shop.send\"]
",
    );
    assert_eq!(
        found,
        [
            "bad_example: nothing is given for `shop.buy \"y\"`, only for `shop.buy(\"a\")`, \
             `shop.buy(\"b\")`, `shop.buy(\"c\")` and 1 more: `shop.buy` alone gives a value for \
             every other call"
        ]
    );
    for source in [
        "on bell when shop.price(\"y\") ?? true => none\nexample {shop.price(\"x\"): 1} gives none\n",
        "action main() { for row in shop.rows(\"b\") { pass } }\nexample {shop.rows(\"a\"): []} gives []\n",
    ] {
        let found = wrong(&source.replace("{ pass }", "{ let x = row }"));
        assert_eq!(found.len(), 1, "{source}: {found:#?}");
        assert!(
            found[0].starts_with("bad_example: nothing is given for `shop."),
            "{found:#?}"
        );
    }
}

fn given(of: &[(&str, Value)]) -> Record {
    let mut record = Record::default();
    for (name, value) in of {
        record.set((*name).into(), value.clone());
    }
    record
}

fn tried(source: &str, line: u32, given: &Record) -> Option<Tried> {
    let host = host();
    try_action(
        &loaded(source, &host),
        line,
        given,
        source,
        &host,
        &Ahead(0),
    )
}

/// A trial says what came before such a use, and where it stands.
#[test]
fn a_trial_says_where_the_use_stands_that_fits_no_call() {
    let source = "action main() {
  defer { shop.send to=\"end\" }
  shop.buy \"x\" as x
  let y = shop.price(x) ?? 0
  shop.send what=y
}

on bell when shop.price(\"z\") == 1 { shop.buy \"x\" }
";
    let assumed = given(&[
        ("shop.buy(\"x\")", Value::text("y")),
        ("shop.price(\"x\")", Value::Int(1)),
    ]);
    let of_action = tried(source, 1, &assumed).expect("the action");
    let missed = of_action.missed.expect("it is missed");
    assert_eq!(missed.at.as_ref().map(|at| at.line), Some(4));
    assert!(
        missed
            .message
            .starts_with("nothing is given for `shop.price(\"y\")`")
    );
    let used: Vec<&str> = of_action.calls.iter().map(|call| &*call.action).collect();
    assert_eq!(used, ["shop.buy"]);

    let of_rule = tried(source, 8, &assumed).expect("the rule");
    let missed = of_rule.missed.expect("its condition is missed");
    assert!(
        missed
            .message
            .starts_with("nothing is given for `shop.price(\"z\")`")
    );
    assert!(of_rule.calls.is_empty() && matches!(of_rule.set_off, Some(Err(_))));

    let all = given(&[
        ("shop.buy(\"x\")", Value::text("y")),
        ("shop.price", Value::Int(1)),
    ]);
    let whole = tried(source, 1, &all).expect("the action");
    assert!(whole.missed.is_none());
    assert_eq!(whole.calls.len(), 3);
    // What is wrong in what is given is told by `Assumed::read`, and nothing is tried.
    let wrong = given(&[("shop.price(1)", Value::Int(1))]);
    assert!(Assumed::read(&wrong, &host()).is_err() && tried(source, 1, &wrong).is_none());
}

/// A word of a command is a name and a value, at the `=` behind the brackets of a call.
#[test]
fn a_call_before_an_equals_sign_is_taken_whole() {
    for (word, parts) in [
        ("n=1", Some(("n", "1"))),
        ("n==1", Some(("n", "=1"))),
        ("a.b(\"x\")=1", Some(("a.b(\"x\")", "1"))),
        (
            "a.b(\"(=\", c=[1, 2]) =1",
            Some(("a.b(\"(=\", c=[1, 2])", "1")),
        ),
        ("a.b(c=(1))=\"=\"", Some(("a.b(c=(1))", "\"=\""))),
        ("a.b(\"x\"", None),
        ("a.b(\"x\")", None),
        ("a.b(\"x\")1=2", None),
        ("=1", None),
        ("n", None),
        ("", None),
    ] {
        assert_eq!(name_and_value(word), parts, "{word}");
    }
}

/// A file has room for very many calls. They are not compared two by two, and a use does not
/// go through them: thirty thousand took more than twenty seconds so, and take less than one.
#[test]
fn very_many_calls_are_read_and_sought_fast() {
    let calls: Vec<String> = (0..30_000)
        .map(|at| format!("  shop.price(\"{at}\"): {at},\n"))
        .collect();
    let source = format!(
        "action main() {{
  let n = 0
  for at in range(10000) {{ set n += shop.price(text(at)) }}
  return n
}}
example {{\n{}}} gives 49995000\n",
        calls.concat()
    );
    let began = Instant::now();
    assert_eq!(wrong(&source), Vec::<String>::new());
    assert!(
        began.elapsed() < Duration::from_secs(10),
        "{:?}",
        began.elapsed()
    );
}

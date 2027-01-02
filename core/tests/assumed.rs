//! What an example or an `--assume` gives for calls with certain arguments, and not for each
//! use of a name (RFC 0017, "The language: examples").

use std::time::{Duration, Instant};

use cotl_core::tools::{Assumed, failing, given_name, name_and_value, read_given, try_action};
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
        ("n =1", Some(("n ", "1"))),
        ("fails shop.buy=1", None),
        ("fails shop.buy(1)=1", None),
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

/// A fact and an action may be given a failure in the place of a value: for each use by its
/// name, however that is written, and for one call.
#[test]
fn what_is_given_may_be_a_failure() {
    for example in [
        "shop.price(\"x\") given {\"shop.price\": fails \"gone\"} fails \"gone\"",
        "shop.price(\"x\") given {shop: {price: fails \"gone\"}} fails \"gone\"",
        "shop.price(\"x\") given {shop: {\"price\": fails {code: \"odd\"}}} fails {code: \"odd\", message: \"\", final: false, result: none}",
        "shop.price(\"x\") given {shop.price(\"x\"): fails f\"gone{1}\"} fails \"gone1\"",
        "total(\"x\", \"y\") given {\"shop.price\": 5, shop.price(\"y\"): fails \"gone\"} fails \"gone\"",
        "total(\"x\", \"y\") given {\"shop.price\": fails \"gone\", shop.price(\"x\"): 1, shop.price(\"y\"): 2} gives 3",
        "[shop.price(\"x\"), total(\"x\", \"y\")] given {\"shop.price\": fails \"gone\", shop.price(\"x\"): 1} fails \"gone\"",
        "shop.price(\"x\") given {\"shop.price\": fails {message: \"m\", final: true, result: {n: 1}}} fails {code: \"failed\", message: \"m\", final: true, result: {n: 1}}",
        // As the host has it: the same call would be refused again.
        "shop.price(\"x\") given {\"shop.price\": fails {code: \"refused\"}} fails {code: \"refused\", final: true}",
        // `??` takes what says that the data has it not, and no other failure.
        "shop.price(\"x\") ?? 7 given {\"shop.price\": fails {code: \"not_there\"}} gives 7",
        "shop.price(\"x\") ?? 7 given {\"shop.price\": fails \"gone\"} fails \"gone\"",
        "shop.open and true given {\"shop.open\": fails \"gone\"} fails \"gone\"",
    ] {
        holds(&format!("{PRICES}example {example}\n"));
    }
}

#[test]
fn a_run_takes_a_failure_that_is_given_as_one_of_its_host() {
    let file = "action main(item, fails: int = 1) {
  shop.buy item retry 2 wait 1s as got else {
    shop.send to=failed.code what=[failed.message, failed.final, failed.result ?? none]
    stop
  }
  for row in shop.rows(item) { shop.send what=row }
  return got
}
";
    for example in [
        // Each try fails so, and a final failure is not tried again.
        "{item: \"x\", \"shop.buy\": fails \"gone\"} gives [\"shop.buy\", \"shop.buy\", \"shop.buy\", {\"shop.send\": {to: \"failed\", what: [\"gone\", false, none]}}]",
        "{item: \"x\", \"shop.buy\": fails {code: \"out\", final: true, result: 3}} gives [\"shop.buy\", {\"shop.send\": {to: \"out\", what: [\"\", true, 3]}}]",
        "{item: \"x\", shop.buy(\"x\"): fails \"gone\", \"shop.buy\": 1} gives [\"shop.buy\", \"shop.buy\", \"shop.buy\", \"shop.send\"]",
        "{item: \"y\", shop.buy(\"x\"): fails \"gone\", \"shop.buy\": 1} gives 1",
        "{item: \"x\", shop.buy(\"x\"): 4, \"shop.buy\": fails \"gone\"} gives 4",
        // A stream fails before its first element.
        "{item: \"x\", \"shop.rows\": fails {code: \"no_rows\"}} fails {code: \"no_rows\"}",
        "{item: \"x\", \"shop.rows\": fails {code: \"no_rows\"}} gives [\"shop.buy\"]",
        "{item: \"x\", shop.rows(\"x\"): fails \"gone\", \"shop.rows\": [1]} fails \"gone\"",
        // What fails not is as it was, and `fails` is a name where no failure stands behind it.
        "{item: \"x\", \"shop.rows\": [1, 2], \"shop.buy\": 4, fails: 2} gives 4",
    ] {
        holds(&format!("{file}example {example}\n"));
    }
    holds(
        "let fails = {n: 1}\nexample [fails.n, {n: fails}] gives [1, {n: {n: 1}}]\nexample shop.price(\"x\") given {\"shop.price\": fails} gives {n: 1}\n",
    );
    holds(
        "on bell when shop.open { shop.buy \"x\" }\nexample {\"shop.open\": true, \"shop.buy\": fails \"gone\"} fails \"gone\"\n",
    );
    assert_eq!(
        wrong(
            "on bell when shop.open { shop.buy \"x\" }\nexample {\"shop.open\": fails \"gone\"} gives [\"shop.buy\"]\n"
        ),
        [
            "bad_example: the rule `on bell` is not set off, since its condition fails with `failed`: gone, and the example was to use [\"shop.buy\"]"
        ]
    );
}

#[test]
fn a_failure_is_given_to_a_fact_or_an_action_alone() {
    let file = "action main(item, more: record = {}) { shop.buy item }\n";
    let only = "`fails` says how a fact or an action fails, and";
    let part = "this is a part of a value";
    for (given, says) in [
        ("item: fails \"x\"", format!("{only} `item` is a parameter of the action")),
        ("item: \"x\", more: {a: fails \"x\"}", format!("{only} {part}")),
        ("item: \"x\", more: {a: [{b: fails \"x\"}]}", String::new()),
        ("item: \"x\", event: {room: fails \"x\"}", format!("{only} the place `counter` has none named `event.room`")),
        ("item: \"x\", \"shop.prise\": fails \"x\"", format!("{only} the place `counter` has none named `shop.prise`")),
        ("item: \"x\", shop: {buy: {now: fails \"x\"}}", format!("{only} the place `counter` has none named `shop.buy.now`")),
        ("item: \"x\", shop.buy(\"x\"): {now: fails \"x\"}", format!("{only} {part}")),
        // A call is a name in the record itself alone.
        ("item: \"x\", shop: {shop.buy(\"x\"): 1}", String::new()),
        ("item: \"x\", (\"shop.buy\"): fails \"x\"", format!("{only} {part}")),
        ("item: \"x\", \"shop.buy\": 1, \"shop.buy\": fails \"x\"", "`shop.buy` is given twice".to_owned()),
        ("item: \"x\", \"shop.buy\": fails \"x\", shop: {buy: fails \"y\"}", "`shop.buy` is given twice".to_owned()),
        ("item: \"x\", \"shop.buy\": fails \"x\", shop: {buy: 1}", "`shop.buy` is given twice".to_owned()),
        ("item: \"x\", shop.buy(\"x\"): 1, shop.buy(\"x\", count=1): fails \"y\"", "`shop.buy(\"x\")` and `shop.buy(\"x\", count=1)` may be one call: two that are given for one name differ in an argument that both write".to_owned()),
        ("item: \"x\", shop.buy(3): fails \"y\"", "`item` of `shop.buy` takes a text, and this is an int".to_owned()),
        ("item: \"x\", \"shop.buy\": fails {}", "`shop.buy`: an empty record says no failure".to_owned()),
        ("item: \"x\", shop.buy(\"x\"): fails {code: \"limit\"}", "`shop.buy(\"x\")`: `limit` is no failure that an example can say: how much may be used is a matter of the place".to_owned()),
        ("item: \"x\", \"shop.buy\": fails {final: 1}", "`shop.buy`: the `final` of a failure is a bool, and this is 1".to_owned()),
    ] {
        let found = wrong(&format!("{file}example {{{given}}} gives [\"shop.buy\"]\n"));
        if says.is_empty() {
            let is_syntax = |said: &String| said.starts_with("syntax: ");
            assert!(found.iter().any(is_syntax), "{given}: {found:?}");
            continue;
        }
        assert_eq!(found, [format!("bad_example: {says}")], "{given}");
    }
    let host = host();
    let found = |given: &str| {
        let source = format!("{file}example {{item: \"x\", {given}}} gives [\"shop.buy\"]\n");
        match load("shop.cotl", &source, &host, &mut NoFiles) {
            Ok(loaded) => loaded.examples(&source, &host, &Ahead(0)).remove(0),
            Err(mut findings) => findings.remove(0),
        }
    };
    let kept = "keep bought = 0\non bell { shop.buy \"x\" }\nexample {bought: fails \"x\"} gives [\"shop.buy\"]\n";
    // This place keeps nothing, which is the first finding.
    let of_kept = format!("bad_example: {only} `bought` is a kept value of the file");
    assert_eq!(wrong(kept)[1..], [of_kept]);
    assert_eq!(found("\"shop.prise\": fails \"x\"").nearest, ["shop.price"]);
    let misread = found("\"shop.buy\": fails {mesage: \"x\"}");
    assert_eq!(misread.nearest, ["message"]);
    assert!(
        misread
            .hint
            .expect("a hint")
            .starts_with("`fails \"MESSAGE\"` is")
    );
    // A value of a `let`, and a record that is built, hold no failure.
    let built = "example {(k): fails \"x\" for k in [\"shop.buy\"]} gives [\"shop.buy\"]\n";
    assert_eq!(wrong(&format!("{file}{built}")).len(), 1);
    assert!(wrong("let a = {\"shop.buy\": fails \"x\"}\n")[0].starts_with("syntax: "));
}

/// What a command gives is as what an example gives, by the text behind the `=`.
#[test]
fn a_command_gives_a_failure_by_the_same_words() {
    let said = |written: &str| {
        let (said, value) = read_given("shop.buy", written).expect(written);
        assert_eq!(given_name(&said), "shop.buy");
        (said, value)
    };
    for (written, name, text) in [
        ("fails \"x\"", failing("shop.buy"), "x"),
        (" fails  'x'", failing("shop.buy"), "x"),
        ("fails\"x\"", failing("shop.buy"), "x"),
        ("fails f\"x\"", failing("shop.buy"), "x"),
        ("\"fails\"", "shop.buy".to_owned(), "fails"),
    ] {
        let (said, value) = said(written);
        let is_text = matches!(&value, Value::Text(value) if value.as_str() == text);
        assert!(said == name && is_text, "{written}: {said}, {value:?}");
    }
    assert!(read_given("shop.buy", "fails").is_err() && read_given("shop.buy", "fails {").is_err());
    // A longer word is told as it was written.
    let longer = read_given("shop.buy", "failsafe").expect_err("no value");
    assert!(longer.to_string().contains("`failsafe`"), "{longer}");
    let source = "action main() { shop.buy \"x\" else { shop.send to=failed.message } }\n";
    let (name, value) = said("fails {code: \"gone\", message: \"none left\"}");
    let given = given(&[(&name, value)]);
    let host = host();
    assert!(Assumed::read(&given, &host).is_ok());
    let tried = tried(source, 1, &given).expect("a trial");
    let send = tried.calls[1].args.get_str("to");
    assert!(matches!(send, Some(Value::Text(text)) if text.as_str() == "none left"));
    let (name, value) = read_given("shop.bye", "fails \"x\"").expect("a failure");
    let mut wrong = Record::default();
    wrong.set(name.as_str().into(), value);
    assert_eq!(
        Assumed::read(&wrong, &host).expect_err("no such name"),
        "`shop.bye` cannot fail: the place `counter` has no action and no fact of that name"
    );
}

/// Within the record of what is given a failure has a name with a space. A text that looks so, or a
/// key that is computed, is a key as any other, which names nothing.
#[test]
fn a_key_that_looks_like_a_failure_is_none() {
    holds(
        "let price = shop.price(\"x\")
example price given {\"shop.price\": 1, \"fails note\": 2} gives 1
example price given {\"fails shop.price\": \"gone\", \"shop.price\": 1} gives 1
example price given {(\"fails \" + \"shop.price\"): \"gone\", \"shop.price\": 1} gives 1
example price given {\"fails shop.price\": 2, shop: {price: fails \"gone\"}} fails \"gone\"
example price given {(\"shop.\" + \"price\"): 1, \"fails note\": 2} gives 1
example price given {\"fails shop.price(\\\"x\\\")\": \"gone\", \"shop.price\": 1} gives 1
action main() { return shop.price(\"x\") }
example {\"shop.price\": 1, \"fails note\": 2} gives []
on bell { shop.buy text(event.of) }
example {event: {of: 1}, \"fails bell\": 2} gives [\"shop.buy\"]
",
    );
}

/// A time that an example reads and does not give is the first one there is, and every other one is
/// later. That is a warning of the check, and no host refuses a file for it.
#[test]
fn a_time_that_is_read_and_not_given_is_told() {
    let clock = r#"{"pack": "clock", "facts": [
      {"name": "clock.now", "type": {"type": "string", "format": "date-time"}},
      {"name": "clock.last", "type": {"type": ["string", "null"], "format": "date-time"}},
      {"name": "clock.zone", "type": {"type": "string"}},
      {"name": "clock.of", "type": {"type": "string", "format": "date-time"}, "params": {"type": "object",
        "required": ["what"], "properties": {"what": {"type": "string"}}}}],
      "actions": [{"name": "clock.ring", "params": {"type": "object", "properties": {}}}],
      "events": [{"name": "tick", "fields": {"type": "object", "properties": {}}}]}"#;
    let place = r#"{"place": "tower", "level": 3, "packs": ["clock"]}"#;
    let host = Host::new(
        Place::from_json(place).expect("the place"),
        vec![Pack::from_json(clock).expect("the pack")],
    )
    .expect("the host");
    let at = "time.parse(\"2026-05-01T08:00:00Z\")";
    let source = format!(
        "fn soon(at) = at > clock.now
example soon({at}) gives true
example soon({at}) given {{\"clock.zone\": \"UTC\"}} gives true
example soon({at}) given {{\"clock.now\": {at}}} gives false
example soon({at}) given {{clock: {{now: {at}}}}} gives false
example soon({at}) given {{\"clock.now\": fails \"x\"}} fails \"x\"
example [clock.last, clock.zone] gives [none, \"\"]
example [clock.of(\"a\"), clock.of(\"b\"), clock.now] == [] gives false
on tick when soon({at}) {{ clock.ring }}
example {{}} gives [\"clock.ring\"]
example {{\"clock.now\": {at}}} gives []
action late() {{ if clock.now > {at} {{ clock.ring }} }}
example {{}} gives []
"
    );
    let told = cotl_core::check_file("tower.cotl", &source, &host, &mut NoFiles);
    let told: Vec<String> = told
        .iter()
        .map(|found| {
            let fact = found.message.split('`').nth(1).unwrap_or_default();
            assert!(!found.is_error() && found.code.as_str() == "fact_not_given");
            format!(
                "{} {fact}: {}",
                found.start.line,
                found.hint.as_deref().unwrap_or("")
            )
        })
        .collect();
    let field = |fact: &str| format!("\"{fact}\": {at}");
    let alone = |fact: &str| format!("`example VALUE given {{{}}} gives VALUE`", field(fact));
    let beside = |fact: &str| format!("`{}` in the record of what it is given", field(fact));
    assert_eq!(
        told,
        [
            format!("2 clock.now: {}", alone("clock.now")),
            format!("3 clock.now: {}", beside("clock.now")),
            format!("8 clock.of: {}", alone("clock.of")),
            format!("8 clock.now: {}", alone("clock.now")),
            format!("10 clock.now: {}", beside("clock.now")),
            format!("13 clock.now: {}", beside("clock.now")),
        ]
    );
    let loaded = load("tower.cotl", &source, &host, &mut NoFiles).expect("a file");
    assert!(loaded.examples(&source, &host, &Ahead(0)).is_empty());
}

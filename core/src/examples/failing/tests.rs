use crate::{Files, Finding, Host, Pack, Place, UseError, Used, check_file};

struct NoFiles;

impl Files for NoFiles {
    fn used(&mut self, _: &str, _: &str) -> Result<Used, UseError> {
        Err("no file is there".into())
    }
}

const PACK: &str = r#"{"pack": "p",
  "facts": [{"name": "size", "type": {"type": "integer"}}],
  "events": [{"name": "came", "fields": {"type": "object", "properties": {"n": {"type": "integer"}}}}],
  "actions": [
    {"name": "say", "main": "text", "effect": [], "params": {"type": "object",
      "properties": {"text": {"type": "string"}}, "required": ["text"]}},
    {"name": "leave", "effect": [], "gives": false, "params": {"type": "object"}}
  ]}"#;

const FILE: &str = r#"
fn half(n) {
  if n % 2 != 0 { fail "odd" }
  return n / 2
}
fn port(t) {
  let n = int(t) ?? 0
  if n < 1 { fail {code: "bad_port", message: f"no port: {t}", result: {given: t, seen: [1, {a: 2, b: 3}]}, final: true} }
  return n
}
fn long(n) {
  let all = []
  for x in range(n) { set all += [x] }
  return all
}
"#;

fn findings(more: &str) -> Vec<Finding> {
    let place = r#"{"place": "p", "level": 3, "packs": ["p"], "units": 20000}"#;
    let host = Host::new(
        Place::from_json(place).unwrap(),
        vec![Pack::from_json(PACK).unwrap()],
    )
    .unwrap();
    check_file("a.cotl", &format!("{FILE}{more}\n"), &host, &mut NoFiles)
}

fn found(more: &str) -> Vec<String> {
    let said = |finding: Finding| {
        assert_eq!(finding.code.as_str(), "bad_example", "{finding:?}");
        finding.message
    };
    findings(more).into_iter().map(said).collect()
}

#[track_caller]
fn holds(more: &str) {
    assert_eq!(found(more), [""; 0], "{more}");
}

#[track_caller]
fn tells(more: &str, message: &str) {
    assert_eq!(found(more), [message], "{more}");
}

#[test]
fn a_failure_that_comes_as_it_is_said_holds() {
    for more in [
        r#"example half(3) fails "odd""#,
        r#"example half(3) fails {code: "failed"}"#,
        r#"example half(3) fails {code: "failed", message: "odd", final: false}"#,
        r#"example half(3) fails {message: "odd"}"#,
        r#"example port("x") fails {code: "bad_port"}"#,
        r#"example port("x") fails {final: true}"#,
        // Of the result only what is written is compared, at every depth.
        r#"example port("x") fails {result: {given: "x"}}"#,
        r#"example port("x") fails {result: {seen: [1, {b: 3}]}}"#,
        r#"example port("x") fails {result: {}}"#,
        // By the language, and what the record gives.
        r#"example int("x") fails {code: "bad_input"}"#,
        r#"example [1][size] given {size: 7} fails {code: "not_there"}"#,
        r#"example half(3) fails {code: "failed", result: none}"#,
        // What stands after it is a value as any other, on a line of its own as well.
        "example half(3)\n  fails f\"{\"o\"}dd\"",
    ] {
        holds(more);
    }
}

#[test]
fn another_failure_is_told_with_both() {
    tells(
        r#"example half(3) fails "even""#,
        r#"the example fails with `failed`: odd, and was to fail with "even""#,
    );
    tells(
        r#"example half(3) fails {code: "bad_port"}"#,
        r#"the example fails with `failed`: odd, and was to fail with {code: "bad_port"}"#,
    );
    tells(
        r#"example half(3) fails {code: "failed", final: true}"#,
        r#"the example fails with `failed`: odd {final: false}, and was to fail with {code: "failed", final: true}"#,
    );
    tells(
        r#"example port("x") fails {result: {given: "y"}}"#,
        r#"the example fails with `bad_port`: no port: x {result: {given: "x", seen: [1, {a: 2, b: 3}]}}, and was to fail with {result: {given: "y"}}"#,
    );
    // Its message says it, and the code is another one than that of `fail "…"`.
    let all = found(
        r#"fn f() { fail {code: "own", message: "odd"} }
example f() fails "odd""#,
    );
    assert_eq!(
        all,
        [r#"the example fails with `own`: odd, and was to fail with "odd""#]
    );
}

#[test]
fn a_value_where_a_failure_was_to_come_is_told() {
    tells(
        r#"example half(4) fails "odd""#,
        r#"the example gives 2.0, and was to fail with "odd""#,
    );
    tells(
        "action go() { say \"x\" }\nexample {} fails {code: \"failed\"}",
        r#"the example gives none, and was to fail with {code: "failed"}"#,
    );
}

/// The run of an action and of a rule, and what the host has as an action that never gives.
#[test]
fn a_run_that_must_fail_is_held_to_its_failure() {
    let action = "action go(n: int) {\n  say \"x\"\n  if n > 1 { fail \"many\" }\n  return n\n}\n";
    holds(&format!(
        "{action}example {{n: 2}} fails \"many\"\nexample {{n: 2}} gives [\"say\"]"
    ));
    tells(
        &format!("{action}example {{n: 1}} fails \"many\""),
        r#"the example gives 1, and was to fail with "many""#,
    );
    holds("on came when event.n > 1 { fail \"many\" }\nexample {event: {n: 2}} fails \"many\"");
    let leaves = found("action go() { leave }\nexample {} fails {code: \"no_such\"}");
    assert_eq!(leaves.len(), 1);
    assert!(
        leaves[0].starts_with("the example fails with `"),
        "{leaves:?}"
    );
}

/// A rule that is not set off has not failed, also where its condition fails.
#[test]
fn a_rule_that_is_not_set_off_has_not_failed() {
    let message =
        r#"the rule is not set off, and the example was to fail with {code: "not_there"}"#;
    tells(
        "on came when event.n > 1 { fail \"many\" }\nexample {event: {n: 1}} fails {code: \"not_there\"}",
        message,
    );
    tells(
        "on came when [1][event.n] == 1 { say \"x\" }\nexample {event: {n: 7}} fails {code: \"not_there\"}",
        message,
    );
}

/// How much may be used is a matter of the place, so no example says a limit.
#[test]
fn a_limit_is_no_failure_that_an_example_says() {
    let all = found("example long(100000) fails {final: true}");
    assert_eq!(all.len(), 1);
    assert!(
        all[0].starts_with("the example fails with `limit`: "),
        "{all:?}"
    );
    tells(
        r#"example long(100000) fails {code: "limit"}"#,
        "`limit` is no failure that an example can say: how much may be used is a matter of the place",
    );
}

#[test]
fn a_value_that_says_no_failure_is_told_with_how_to_write_one() {
    for (value, message) in [
        ("3", "a failure is a text or a record, and this is 3"),
        ("none", "a failure is a text or a record, and this is none"),
        (
            "[\"say\"]",
            "a failure is a text or a record, and this is [\"say\"]",
        ),
        ("{}", "an empty record says no failure"),
        (
            "{code: 3}",
            "the `code` of a failure is a word in lower case, and this is 3",
        ),
        (
            "{code: \"No\"}",
            "the `code` of a failure is a word in lower case, and this is \"No\"",
        ),
        (
            "{code: \"\"}",
            "the `code` of a failure is a word in lower case, and this is \"\"",
        ),
        (
            "{message: 3}",
            "the `message` of a failure is a text, and this is 3",
        ),
        (
            "{final: 1}",
            "the `final` of a failure is a bool, and this is 1",
        ),
        ("{code: \"failed\", why: 1}", "a failure has no field `why`"),
        ("{mesage: \"odd\"}", "a failure has no field `mesage`"),
    ] {
        // Whether the value fails or not, and of a run as of a value.
        for more in [
            format!("example half(3) fails {value}"),
            format!("example half(4) fails {value}"),
            format!("action go() {{ stop }}\nexample {{}} fails {value}"),
        ] {
            let all = findings(&more);
            assert_eq!(all.len(), 1, "{more}: {all:?}");
            assert_eq!(all[0].message, message, "{more}");
            let hint = all[0].hint.as_deref().unwrap_or_default();
            assert!(hint.contains("fail \"MESSAGE\"") && hint.contains("{code: \"CODE\"}"));
            let near: &[&str] = if value.contains("mesage") {
                &["message"]
            } else {
                &[]
            };
            assert_eq!(all[0].nearest, near, "{more}");
        }
    }
    let all = found("example half(3) fails {code: [\"a\"][3]}");
    assert_eq!(all.len(), 1);
    assert!(
        all[0].starts_with("what the example is to fail with fails with `not_there`"),
        "{all:?}"
    );
}

/// `fails` is a word of the language in an example alone, and a name everywhere else.
#[test]
fn fails_is_a_name_everywhere_else() {
    holds(
        "let fails = {fails: 1}\nfn count_of(fails) = fails.fails\nexample fails gives {fails: 1}\nexample count_of(fails) gives 1\nexample fails.other fails {code: \"not_there\"}\naction go(fails) {\n  let n = fails\n  set n = fails\n  say text=n\n}\nexample {fails: \"x\"} gives [\"say\"]",
    );
    for (more, message) in [
        (
            "example half(3)",
            "the end of the file where `gives` was expected",
        ),
        (
            "example half(3) fail \"odd\"",
            "`fail` where `gives` was expected",
        ),
    ] {
        let all = findings(more);
        assert_eq!(all[0].code.as_str(), "syntax");
        assert_eq!(all[0].message, message);
    }
    // It says a failure, and that something fails is not enough.
    assert_eq!(findings("example half(3) fails")[0].code.as_str(), "syntax");
}

/// What takes long to compare ends with the units of an example, and says so.
#[test]
fn a_result_that_holds_more_than_can_be_gone_through_is_not_compared() {
    let deep = "fn deep() {\n  let v = [1]\n  for x in range(40) { set v = [v, v] }\n  return v\n}\nfn f() { fail {code: \"own\", result: deep()} }\nexample f() fails {result: deep()}";
    let all = found(deep);
    assert_eq!(all.len(), 1);
    assert!(
        all[0].contains("is not compared") && all[0].contains("`limit`"),
        "{all:?}"
    );
}

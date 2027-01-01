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
        r#"the example fails at line 3 with `failed`: odd, and was to fail with "even""#,
    );
    tells(
        r#"example half(3) fails {code: "bad_port"}"#,
        r#"the example fails at line 3 with `failed`: odd, and was to fail with {code: "bad_port"}"#,
    );
    tells(
        r#"example half(3) fails {code: "failed", final: true}"#,
        r#"the example fails at line 3 with `failed`: odd {final: false}, and was to fail with {code: "failed", final: true}"#,
    );
    tells(
        r#"example port("x") fails {result: {given: "y"}}"#,
        r#"the example fails at line 8 with `bad_port`: no port: x {result: {given: "x", seen: [1, {a: 2, b: 3}]}}, and was to fail with {result: {given: "y"}}"#,
    );
    // Its message says it, and the code is another one than that of `fail "…"`.
    let all = found(
        r#"fn f() { fail {code: "own", message: "odd"} }
example f() fails "odd""#,
    );
    assert_eq!(
        all,
        [r#"the example fails at line 16 with `own`: odd, and was to fail with "odd""#]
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
        r#"the example of `go` gives none, and was to fail with {code: "failed"}"#,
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
        r#"the example of `go` gives 1, and was to fail with "many""#,
    );
    holds("on came when event.n > 1 { fail \"many\" }\nexample {event: {n: 2}} fails \"many\"");
    let leaves = found("action go() { leave }\nexample {} fails {code: \"no_such\"}");
    assert_eq!(leaves.len(), 1);
    assert!(
        leaves[0].starts_with("the example of `go` fails at line 16 with `"),
        "{leaves:?}"
    );
}

/// A rule that is not set off has not failed, also where its condition fails.
#[test]
fn a_rule_that_is_not_set_off_has_not_failed() {
    let message = r#"the rule `on came` is not set off, and the example was to fail with {code: "not_there"}"#;
    tells(
        "on came when event.n > 1 { fail \"many\" }\nexample {event: {n: 1}} fails {code: \"not_there\"}",
        message,
    );
    // Why its condition fails is said, since that is what the author looks for.
    tells(
        "on came when [1][event.n] == 1 { say \"x\" }\nexample {event: {n: 7}} fails {code: \"not_there\"}",
        r#"the rule `on came` is not set off, since its condition fails with `not_there`: the list has 1 elements, and none at 7, and the example was to fail with {code: "not_there"}"#,
    );
}

/// How much may be used is a matter of the place, so no example says a limit.
#[test]
fn a_limit_is_no_failure_that_an_example_says() {
    let all = found("example long(100000) fails {final: true}");
    assert_eq!(all.len(), 1);
    assert!(
        all[0].starts_with("the example fails at line 13 with `limit`: "),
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

/// A run that failed on its way used fewer actions than the example names. Why it failed is
/// said, since the mistake is often in the data, and neither in the rule nor in the list.
#[test]
fn a_run_that_failed_says_so_where_its_calls_are_others() {
    const RULE: &str = "on came {\n  say \"a\"\n  say json.parse(\"1\")\n  say \"b\"\n}\n";
    let first = FILE.lines().count() + 1;
    let (line, example) = (first + 2, first + 5);
    let all = findings(&format!(
        "{RULE}example {{}} gives [\"say\", \"say\", \"say\"]"
    ));
    let [finding] = all.as_slice() else {
        panic!("{all:?}")
    };
    assert_eq!(
        finding.message,
        format!(
            r#"the example of the rule `on came` uses ["say"], and not ["say", "say", "say"]: the run failed at line {line} with `bad_arguments`: `text` of `say` takes a text, and this is an int"#
        )
    );
    let failure = finding.failure.as_ref().expect("the failure");
    assert_eq!(failure.code.as_str(), "bad_arguments");
    assert_eq!(failure.at.as_ref().map(|at| at.line as usize), Some(line));
    assert!(failure.about.is_some());
    let json = finding.to_json("a.cotl");
    let has = format!(
        r#", "failure": {{"code": "bad_arguments", "message": "`text` of `say` takes a text, and this is an int", "by": "language", "about": {}, "file": "a.cotl", "line": {line}}}}}"#,
        failure.about.as_ref().expect("the parts").to_json()
    );
    assert!(json.ends_with(&has), "{json}\n{has}");
    assert!(json.contains(&format!(r#""line": {example}, "#)), "{json}");
    // A list that holds says nothing of it, as before.
    holds(&format!("{RULE}example {{}} gives [\"say\"]"));
    // The run that ends well has no failure to tell.
    let all = findings("on came { say \"a\" }\nexample {} gives []");
    assert_eq!(
        all[0].message,
        r#"the example of the rule `on came` uses ["say"], and not []"#
    );
    assert_eq!(all[0].failure, None);
}

/// An example belongs to what stands above it, which each finding of it names. What the file
/// itself writes stays as it is.
#[test]
fn an_example_that_does_not_hold_says_whose_it_is() {
    let all = found(
        r#"action one() { say "a" }
example {} gives ["say"]
example {} gives []
example {} gives [{say: {text: "the example"}}]
action two() { say "b" }
example {} gives []
on came when event.n > 1 { say "c" }
example {event: {n: 1}} gives ["say"]
example {event: {n: 2}} gives []"#,
    );
    assert_eq!(
        all,
        [
            r#"the example of `one` uses ["say"], and not []"#,
            r#"`text` of `say`, call 1 of the example of `one`, is "a", and not "the example""#,
            r#"the example of `two` uses ["say"], and not []"#,
            r#"the rule `on came` is not set off, and the example was to use ["say"]"#,
            r#"the example of the rule `on came` uses ["say"], and not []"#,
        ]
    );
}

/// A step of another file is named with its file, and an example of a used file that does not
/// hold carries its failure to where the file is named.
#[test]
fn a_failure_in_another_file_says_which() {
    struct Lib;
    impl Files for Lib {
        fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
            let held = path == "held.cotl";
            let wrong = "example {n: 1} gives [\"say\", \"say\"]\n";
            let text = format!(
                "action loud(n: int) {{\n  say \"a\"\n  say [\"b\"][n]\n}}\n{}",
                if held { "" } else { wrong }
            );
            Ok(Used {
                name: path.to_owned(),
                text,
            })
        }
    }
    let place = r#"{"place": "p", "level": 3, "packs": ["p"], "units": 20000, "calls": 20}"#;
    let host = Host::new(
        Place::from_json(place).unwrap(),
        vec![Pack::from_json(PACK).unwrap()],
    )
    .unwrap();
    let source =
        "use \"held.cotl\" as lib\non came { lib.loud 1 }\nexample {} gives [\"say\", \"say\"]\n";
    let all = check_file("a.cotl", source, &host, &mut Lib);
    assert_eq!(all.len(), 1, "{all:?}");
    assert!(
        all[0]
            .message
            .contains(": the run failed at held.cotl:3 with `not_there`: "),
        "{}",
        all[0].message
    );
    let source = "use \"wrong.cotl\" as lib\non came { lib.loud 1 }\n";
    let all = check_file("a.cotl", source, &host, &mut Lib);
    assert_eq!(all.len(), 1, "{all:?}");
    let failure = all[0].failure.as_ref().expect("that of the example");
    assert_eq!(
        failure.at.as_ref().map(|at| (&*at.file, at.line)),
        Some(("wrong.cotl", 3))
    );
}

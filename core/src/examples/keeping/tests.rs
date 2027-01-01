use crate::{Files, Finding, Host, Pack, Place, UseError, Used, check_file};

struct NoFiles;

impl Files for NoFiles {
    fn used(&mut self, _: &str, _: &str) -> Result<Used, UseError> {
        Err("no file is there".into())
    }
}

const PACK: &str = r#"{"pack": "p", "facts": [],
  "events": [{"name": "came", "fields": {"type": "object", "properties": {
    "n": {"type": "integer"}, "to": {"type": "string"}}}}],
  "actions": [{"name": "say", "main": "text", "effect": [], "params": {"type": "object",
    "properties": {"text": {"type": "string"}}, "required": ["text"]}}]}"#;

const FILE: &str = r#"
keep washing = false
keep seen = {}
keep count = 2

on came mode parallel 9 when event.to != "none" {
  set washing = event.to == "on"
  set count += 1
  let n = event.n ?? 0
  if n == 7 { fail "seven" }
  say event.to
  set seen = {last: {to: event.to, n: n}}
}
"#;

fn findings(more: &str) -> Vec<Finding> {
    let place = r#"{"place": "p", "level": 3, "packs": ["p"], "units": 20000, "keeps": true}"#;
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
fn what_a_run_leaves_is_as_the_example_says() {
    for more in [
        r#"example {event: {to: "on"}} keeps {washing: true}"#,
        r#"example {event: {to: "on"}} gives ["say"] keeps {washing: true, count: 3}"#,
        r#"example {event: {to: "x"}, washing: true, count: 8} gives none keeps {washing: false, count: 9}"#,
        r#"example {event: {to: "on", n: 1}} keeps {seen: {last: {to: "on", n: 1}}}"#,
        // A name in quotes, a value that is computed, and a line of its own.
        "example {event: {to: \"on\"}}\n  gives none\n  keeps {\"count\": 1 + 2}",
        // What a run set before it failed counts, and what it did not come to does not.
        r#"example {event: {to: "on", n: 7}} fails "seven" keeps {washing: true, seen: {}}"#,
        r#"example {event: {to: "on", n: 7}} keeps {count: 3}"#,
        // A rule that is not set off leaves what is given, and else what `keep` says.
        r#"example {event: {to: "none"}, washing: true} gives [] keeps {washing: true, count: 2}"#,
        // An `int` is equal to a `num` of its size, as `==` has it.
        r#"example {event: {to: "on"}} keeps {count: 3.0}"#,
    ] {
        holds(more);
    }
}

/// An action of the file as well, with its deferred steps done.
#[test]
fn an_action_is_held_to_what_it_leaves() {
    let action = "action wash(n: int) {\n  defer { set count = 0 }\n  set count = n\n  set washing = count == n\n}\n";
    holds(&format!(
        "{action}example {{n: 5}} keeps {{count: 0, washing: true}}"
    ));
    tells(
        &format!("{action}example {{n: 5}} keeps {{count: 5}}"),
        "`count` is kept as 0, and was to be 5",
    );
}

#[test]
fn each_kept_value_that_is_otherwise_is_told() {
    tells(
        r#"example {event: {to: "on"}} gives ["say"] keeps {washing: false, seen: {last: {to: "on", n: 0}}, count: 4}"#,
        "`washing` is kept as true, and was to be false; `count` is kept as 3, and was to be 4",
    );
    // A record must be equal as a whole, and not only where it is written.
    tells(
        r#"example {event: {to: "on"}} keeps {seen: {}}"#,
        r#"`seen` is kept as {last: {to: "on", n: 0}}, and was to be {}"#,
    );
    tells(
        r#"example {event: {to: "on"}} keeps {seen: {last: {to: "on"}}}"#,
        r#"`seen` is kept as {last: {to: "on", n: 0}}, and was to be {last: {to: "on"}}"#,
    );
    tells(
        r#"example {event: {to: "none"}} keeps {washing: true}"#,
        "the rule `on came` is not set off: `washing` is kept as false, and was to be true",
    );
    // A failure that the example does not say is what kept it so.
    tells(
        r#"example {event: {to: "on", n: 7}} keeps {seen: {last: {to: "on", n: 7}}}"#,
        r#"`seen` is kept as {}, and was to be {last: {to: "on", n: 7}}; the run failed at line 10 with `failed`: seven"#,
    );
    tells(
        r#"example {event: {to: "on", n: 7}} fails "seven" keeps {count: 2}"#,
        "`count` is kept as 3, and was to be 2",
    );
    // What the run gives and what it keeps are two findings.
    assert_eq!(
        found(r#"example {event: {to: "on"}} gives ["shout"] keeps {count: 2}"#).len(),
        1
    );
    assert_eq!(
        found(r#"example {event: {to: "on"}} gives [] keeps {count: 2}"#),
        [
            r#"the example of the rule `on came` uses ["say"], and not []"#,
            "`count` is kept as 3, and was to be 2"
        ]
    );
}

#[test]
fn a_long_list_of_differences_is_cut() {
    let keeps: String = (0..20).map(|n| format!("keep k{n} = {n}\n")).collect();
    let said: Vec<String> = (0..20).map(|n| format!("k{n}: none")).collect();
    let all = found(&format!(
        "{keeps}action go() {{ stop }}\nexample {{}} keeps {{{}}}",
        said.join(", ")
    ));
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].matches("is kept as").count(), 12);
    assert!(
        all[0].ends_with("; 8 more are not as they were to be"),
        "{all:?}"
    );
}

#[test]
fn what_names_no_kept_value_of_the_file_is_refused() {
    let run = r#"example {event: {to: "on"}} keeps "#;
    for (value, message, near) in [
        (
            "{wasing: true}",
            "the file has no kept value `wasing`",
            "washing",
        ),
        ("{\"other\": 1}", "the file has no kept value `other`", ""),
        ("{}", "an empty record says nothing of what is kept", ""),
        ("true", "what is kept is a written record", ""),
        ("[washing]", "what is kept is a written record", ""),
        (
            "{(\"cou\" + \"nt\"): 3}",
            "the name of a kept value is written",
            "",
        ),
    ] {
        let all = findings(&format!("{run}{value}"));
        assert_eq!(all.len(), 1, "{value}: {all:?}");
        assert_eq!(all[0].code.as_str(), "bad_example", "{value}");
        assert_eq!(all[0].message, message, "{value}");
        assert_eq!(all[0].nearest.join(" "), near, "{value}");
        assert!(
            all[0]
                .hint
                .as_deref()
                .unwrap_or_default()
                .contains("keeps {NAME: VALUE}")
        );
    }
    let all = found(&format!("{run}{{count: [1][3]}}"));
    assert!(
        all.len() == 1
            && all[0].starts_with(
                "what the example of the rule `on came` is to keep fails with `not_there`"
            ),
        "{all:?}"
    );
}

#[test]
fn an_example_of_a_value_keeps_nothing() {
    for more in [
        "example 1 + 1 gives 2 keeps {count: 2}",
        "example 1 + 1 keeps {count: 2}",
        "example count given {count: 2} gives 2 keeps {count: 2}",
        "fn f() = 1\nexample {a: 1} gives {a: 1} keeps {count: 2}",
    ] {
        tells(more, "an example of a value sets no kept value");
    }
}

/// Who writes what is kept after `gives` is told of `keeps`.
#[test]
fn a_kept_value_after_gives_names_the_word_for_it() {
    let hint = |more: &str| {
        let all = findings(more);
        assert_eq!(all.len(), 1, "{all:?}");
        all[0].hint.clone().unwrap_or_default()
    };
    let run = "action wash() { set washing = true }\nexample {} gives ";
    assert!(hint(&format!("{run}{{washing: true}}")).contains("`keeps {washing: VALUE}`"));
    assert!(!hint(&format!("{run}{{other: true}}")).contains("keeps"));
    let gives = "action wash() { return {n: 1} }\nexample {} gives {washing: true}";
    assert!(!hint(gives).contains("keeps"));
}

/// `keeps` is a word of the language in an example alone, and a name everywhere else.
#[test]
fn keeps_is_a_name_everywhere_else() {
    holds(
        "let keeps = {keeps: 1}\nfn count_of(keeps) = keeps.keeps\nexample keeps gives {keeps: 1}\nexample count_of(keeps) gives 1\naction go(keeps: int) { return keeps }\nexample {keeps: 1} gives 1 keeps {count: 2}\nexample {keeps: 2} gives keeps.keeps + 1 keeps {count: 2}",
    );
    let all = findings("example {event: {to: \"on\"}} keeps");
    assert_eq!(all[0].code.as_str(), "syntax");
    let all = findings("example {event: {to: \"on\"}} kepes {count: 1}");
    assert_eq!(all[0].message, "`kepes` where `gives` was expected");
}

/// What takes long to compare ends with the units of an example, and says so.
#[test]
fn a_kept_value_that_holds_more_than_can_be_gone_through_is_not_compared() {
    let all = found(
        "fn deep() {\n  let v = [1]\n  for x in range(40) { set v = [v, v] }\n  return v\n}\nkeep big = none\naction go() { stop }\nexample {big: deep()} keeps {big: deep()}",
    );
    assert_eq!(all.len(), 1);
    assert!(
        all[0].contains("is not compared") && all[0].contains("`limit`"),
        "{all:?}"
    );
}

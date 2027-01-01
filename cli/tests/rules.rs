//! The tool on a file of rules: a rule that is tried with an event, the effects of a
//! rule, and its examples. No host runs rules here: all of it is worked out.

use std::path::PathBuf;
use std::process::{Command, Output};

mod common;

use common::Starts;

/// A folder of one test, which is removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let folder = common::temp_dir().join(format!("cotl-rules-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("the folder is made");
        Self(folder)
    }

    fn file(&self, name: &str, text: &str) -> String {
        let path = self.0.join(name);
        std::fs::write(&path, text).expect("the file is written");
        path.to_str().expect("a path of UTF-8").to_owned()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The pack of a listener for hooks, with what the rules below use of a host.
const PACK: &str = r#"{
  "pack": "hooks",
  "version": 1,
  "facts": [
    {"name": "env", "effect": ["reads"],
     "params": {"type": "object", "properties": {"name": {"type": "string"}}, "required": ["name"]}}
  ],
  "actions": [
    {"name": "proc.run", "main": "command", "effect": ["starts"],
     "params": {"type": "object", "additionalProperties": true, "properties": {"command": {}}}},
    {"name": "out.print", "main": "text", "effect": [], "params": {"type": "object", "properties": {"text": {}}}}
  ],
  "events": [
    {"name": "tick"},
    {"name": "http.post", "within": 60, "asked_for": {"type": "string"},
     "fields": {"type": "object"},
     "answers": [
       {"name": "respond", "main": "status",
        "params": {"type": "object",
                   "properties": {"status": {"type": "integer"}, "text": {"type": "string"}},
                   "required": ["status"]}}
     ],
     "combine": "first"}
  ]
}"#;

const PLACE: &str =
    r#"{"place": "serve", "level": 2, "packs": ["hooks"], "units": 1000000, "calls": 100}"#;

const RULES: &str = r#"fn signed(request) = env("HOOK_TOKEN") != none and request.headers["x-hook-token"] == env("HOOK_TOKEN")

on http.post "/hooks/deploy" mode queue 3 when signed(event) {
  if event.json.ref != "refs/heads/main" {
    return respond(202, text="not the main branch")
  }
  proc.run ["git", "pull", "--ff-only"] within=30s
  return respond(200, text="in place")
}
"#;

/// The tool with a command, the files of a pack and of a place, and more words.
fn tool(scratch: &Scratch, command: &[&str], words: &[&str]) -> Output {
    let pack = scratch.file("hooks.json", PACK);
    let place = scratch.file("place.json", PLACE);
    Command::new(env!("CARGO_BIN_EXE_cotl"))
        .args(command)
        .args(["--pack", &pack, "--place", &place])
        .args(words)
        .ended()
}

fn out(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn err(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn a_rule_is_tried_with_an_event_and_says_whether_it_is_set_off() {
    let scratch = Scratch::new("try");
    let file = scratch.file("hooks.cotl", RULES);
    let at = format!("{file}:3");
    let token = ["--assume", "env=\"t\""];
    let tried = |event: &str| {
        let mut words = vec![at.as_str(), "--event", event];
        words.extend(token);
        tool(&scratch, &["try"], &words)
    };

    // The right token: the rule is set off, and its run is worked out.
    let pushed = tried(r#"{"headers": {"x-hook-token": "t"}, "json": {"ref": "refs/heads/main"}}"#);
    assert_eq!(pushed.status.code(), Some(0), "{}", err(&pushed));
    let lines: Vec<String> = out(&pushed).lines().map(str::to_owned).collect();
    assert_eq!(lines[0], "on http.post \"/hooks/deploy\": set off");
    // The condition, and the fact that it read through the function of the file:
    // once, though the function reads it twice.
    assert_eq!(lines[1], "when signed(event)");
    assert_eq!(lines[2], "read env(\"HOOK_TOKEN\") = \"t\"");
    assert_eq!(lines[3], "used 19 of 1,000,000 units");
    assert!(lines[4].ends_with(":7: proc.run [\"git\", \"pull\", \"--ff-only\"] within=30s"));
    assert_eq!(
        lines[5],
        "gives {answer: \"respond\", status: 200, text: \"in place\"}"
    );
    assert!(lines[6].starts_with("used "), "{}", lines[6]);
    assert_eq!(lines.len(), 7);

    // A wrong one: the condition does not hold, and nothing is worked out.
    let wrong = tried(r#"{"headers": {"x-hook-token": "u"}, "json": {}}"#);
    assert_eq!(wrong.status.code(), Some(1));
    assert_eq!(
        out(&wrong),
        "on http.post \"/hooks/deploy\": not set off\nwhen signed(event)\nread env(\"HOOK_TOKEN\") = \"t\"\nused 17 of 1,000,000 units\n"
    );

    // No header: the condition fails, and a condition that fails does not hold. What
    // it read up to there is said.
    let bare = tried(r#"{"headers": {}}"#);
    assert_eq!(bare.status.code(), Some(1));
    assert_eq!(
        out(&bare),
        "on http.post \"/hooks/deploy\": not set off: its condition fails with not_there: the record has no field `x-hook-token`\nwhen signed(event)\nread env(\"HOOK_TOKEN\") = \"t\"\nused 11 of 1,000,000 units\n"
    );

    // Nothing is assumed for the fact: it is the empty value of its type, and the
    // lines say that this is why the rule is not set off.
    let none = tool(
        &scratch,
        &["try"],
        &[&at, "--event", r#"{"headers": {"x-hook-token": "t"}}"#],
    );
    assert_eq!(none.status.code(), Some(1));
    assert_eq!(
        out(&none),
        "on http.post \"/hooks/deploy\": not set off\nwhen signed(event)\nread env(\"HOOK_TOKEN\") = none\nused 9 of 1,000,000 units\n"
    );

    // As lines of JSON, on a line inside the rule.
    let inside = format!("{file}:5");
    let other = tool(
        &scratch,
        &["try", "--json"],
        &[
            &inside,
            "--event",
            r#"{"headers": {"x-hook-token": "t"}, "json": {"ref": "refs/heads/dev"}}"#,
            "--assume",
            "env=\"t\"",
        ],
    );
    assert_eq!(other.status.code(), Some(0), "{}", err(&other));
    let lines: Vec<String> = out(&other).lines().map(str::to_owned).collect();
    assert_eq!(
        lines[0],
        r#"{"kind": "rule", "rule": "on http.post \"/hooks/deploy\"", "set_off": true}"#
    );
    assert_eq!(
        lines[1],
        r#"{"kind": "value", "when": "signed(event)", "holds": true, "read": {"env(\"HOOK_TOKEN\")": "t"}, "units": 19}"#
    );
    assert_eq!(
        lines[2],
        r#"{"kind": "gives", "value": {"answer": "respond", "status": 202, "text": "not the main branch"}}"#
    );
    assert_eq!(
        lines[3],
        r#"{"kind": "summary", "rule": "on http.post \"/hooks/deploy\"", "calls": 0, "units": 17}"#
    );
    assert_eq!(lines.len(), 4);

    // An event that is no object is refused.
    let list = tool(&scratch, &["try"], &[&at, "--event", "[1]"]);
    assert_eq!(list.status.code(), Some(2));
    assert!(err(&list).contains("--event takes an object of JSON"));
}

/// A rule whose condition has texts that go over lines: in double quotes, in a text
/// with values, with a carriage return in it, and in single quotes, which read no
/// escape.
const OVER_LINES: &str = "on job when event.line != \"a\nb\"\n    and event.line != f\"c\n{event.line}\r\nd\"\n    and event.line != 'e\nf \"g\" \\n' {\n  out.print \"x\"\n}\n";

#[test]
fn the_condition_of_a_trial_is_one_line_where_its_texts_go_over_lines() {
    let scratch = Scratch::new("over-lines");
    let file = scratch.file("job.cotl", OVER_LINES);
    let tried = |file: &str, event: &str| {
        let at = format!("{file}:1");
        let tried = Command::new(env!("CARGO_BIN_EXE_cotl"))
            .env_clear()
            .args(["try", &at, "--place", "serve", "--lines", "job"])
            .args(["--event", event])
            .ended();
        assert_eq!(err(&tried), "");
        out(&tried)
    };
    // A line end in double quotes, and in a piece of a text with values, is its
    // escape, which is the same text. A text in single quotes has no escape, and is
    // written as a value is.
    let when = r#"when event.line != "a\nb" and event.line != f"c\n{event.line}\r\nd" and event.line != "e\nf \"g\" \\n""#;
    let holds = tried(&file, r#"{"line": "q"}"#);
    let used = "used 4 of 10,000,000 units, 1 of 10,000 calls";
    // The units of the condition are on a line of their own, before those of the run.
    let looked = "used 18 of 10,000,000 units";
    assert_eq!(
        holds,
        format!(
            "on job: set off\n{when}\n{looked}\n{file}:8: out.print \"x\"\ngives none\n{used}\n"
        )
    );
    // What is printed is the condition: a rule that is written with it says the same
    // line, and holds for the same events.
    let again = scratch.file(
        "again.cotl",
        &format!("on job {when} {{\n  out.print \"x\"\n}}\n"),
    );
    assert_eq!(
        tried(&again, r#"{"line": "q"}"#),
        format!(
            "on job: set off\n{when}\n{looked}\n{again}:2: out.print \"x\"\ngives none\n{used}\n"
        )
    );
    for (event, units) in [
        (r#"{"line": "a\nb"}"#, 9),
        (r#"{"line": "e\nf \"g\" \\n"}"#, 18),
    ] {
        let not = format!("on job: not set off\n{when}\nused {units} of 10,000,000 units\n");
        assert_eq!(tried(&file, event), not, "{event}");
        assert_eq!(tried(&again, event), not, "{event}");
    }
    // As a line of JSON, the condition is that one line too.
    let json = Command::new(env!("CARGO_BIN_EXE_cotl"))
        .env_clear()
        .args(["try", &format!("{file}:1"), "--json"])
        .args(["--place", "serve", "--lines", "job"])
        .args(["--event", r#"{"line": "q"}"#])
        .ended();
    let said = out(&json);
    let value = said
        .lines()
        .find(|line| line.starts_with("{\"kind\": \"value\""))
        .expect("a line of the kind `value`");
    assert!(
        value.contains(r#""when": "event.line != \"a\\nb\" and "#),
        "{value}"
    );
}

/// Rules whose conditions read a kept value, stand on several lines with a comment,
/// read nothing, and read more facts than a trial lists.
const READS: &str = r##"keep failures = 2

on build mode restart when failures >= 2   # the third in a row
    and event.branch == f"ma{"#"}in"
    and env("CI") != "off" {
  out.print "building"
}

on build when event.branch == "main" => "yes"

on build { out.print "always" }

on build when len([env(text(n)) for n in range(1500)]) == 1500 and clock.now != none {
  out.print "many"
}
"##;

#[test]
fn a_trial_says_the_condition_of_a_rule_and_what_it_read() {
    let scratch = Scratch::new("reads");
    let file = scratch.file("build.cotl", READS);
    let tried = |line: u32, words: &[&str]| {
        let at = format!("{file}:{line}");
        let mut all = vec!["try", at.as_str(), "--place", "serve", "--lines", "build"];
        all.extend(words);
        Command::new(env!("CARGO_BIN_EXE_cotl"))
            .env_clear()
            .args(all)
            .ended()
    };
    // The condition on one line, without its comment and with the text that has a
    // `#` in it as it is written. The kept value is what its `keep` says. What stands
    // after an `and` that did not hold was not read, and is not listed.
    let when = r##"when failures >= 2 and event.branch == f"ma{"#"}in" and env("CI") != "off""##;
    let other = tried(3, &["--event", r#"{"branch": "dev"}"#]);
    assert_eq!(other.status.code(), Some(1), "{}", err(&other));
    assert_eq!(
        out(&other),
        format!("on build: not set off\n{when}\nread failures = 2\nused 12 of 10,000,000 units\n")
    );
    // With the branch that it asks for, the fact is read as well: in the order in
    // which the condition read them.
    let main = tried(5, &["--event", r##"{"branch": "ma#in"}"##]);
    assert_eq!(main.status.code(), Some(0), "{}", err(&main));
    let said = out(&main);
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(
        lines[..5],
        [
            "on build: set off",
            when,
            "read failures = 2",
            "read env(\"CI\") = none",
            "used 14 of 10,000,000 units"
        ]
    );
    // A kept value that is given is that one, and the first `and` ends it there.
    let given = tried(3, &["--event", "{}", "--assume", "failures=1", "--json"]);
    assert_eq!(given.status.code(), Some(1), "{}", err(&given));
    let said = out(&given);
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(lines.len(), 3, "{said}");
    assert_eq!(
        lines[1],
        r##"{"kind": "value", "when": "failures >= 2 and event.branch == f\"ma{\"#\"}in\" and env(\"CI\") != \"off\"", "holds": false, "read": {"failures": 1}, "units": 5}"##
    );
    // A rule that is not set off has its summary too: the last line is one always.
    assert_eq!(
        lines[2],
        r#"{"kind": "summary", "rule": "on build", "calls": 0, "units": 0}"#
    );

    // A condition that reads nothing but its event has its line and no other.
    let event = tried(9, &["--event", r#"{"branch": "main"}"#]);
    assert_eq!(
        out(&event),
        "on build: set off\nwhen event.branch == \"main\"\nused 7 of 10,000,000 units\ngives \"yes\"\nused 4 of 10,000,000 units, 0 of 10,000 calls\n"
    );
    // A rule without a condition has none of these lines.
    let always = tried(11, &["--event", "{}"]);
    let said = out(&always);
    assert!(said.starts_with("on build: set off\n"), "{said}");
    assert!(
        !said.contains("\nwhen ") && !said.contains("\nread "),
        "{said}"
    );

    // Of 1,501 facts the first thousand are listed, and the rest is counted.
    let many = tried(13, &["--event", "{}"]);
    assert_eq!(many.status.code(), Some(0), "{}", err(&many));
    let said = out(&many);
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(lines[2], "read env(\"0\") = none");
    assert_eq!(lines[1001], "read env(\"999\") = none");
    assert_eq!(lines[1002], "read 501 more");
    assert_eq!(lines[1003], "used 7,509 of 10,000,000 units");
    assert!(
        lines[1004].ends_with("out.print \"many\""),
        "{}",
        lines[1004]
    );
    let many = tried(13, &["--event", "{}", "--json"]);
    let said = out(&many);
    let value = said.lines().nth(1).expect("the line of the condition");
    assert!(
        value.starts_with(r#"{"kind": "value", "when": "len("#),
        "{value}"
    );
    assert_eq!(value.matches("\"env(").count(), 1_000);
    assert!(
        value.ends_with(r#""env(\"999\")": null}, "more": 501, "units": 7509}"#),
        "{value}"
    );
}

/// Rules with `held`, with `every`, with both, and with neither but a wait of their
/// own in their steps.
const WAITS: &str = r#"on job held 2m when event.state == "blocked" {
  out.print "still blocked"
}

on job every 15m when event.state == "blocked" {
  out.print "again"
}

on job held 90s every 1h when event.state == "blocked" {
  wait until env("X") == "y" up to 5s else pass
  out.print "both"
}

on job when event.state == "blocked" {
  wait until env("X") == "y" up to 5s else pass
  out.print "neither"
}
"#;

#[test]
fn the_summary_of_a_trial_says_the_modifiers_that_would_have_waited() {
    let scratch = Scratch::new("waits");
    let file = scratch.file("waits.cotl", WAITS);
    let summary = |line: u32| {
        let tried = Command::new(env!("CARGO_BIN_EXE_cotl"))
            .env_clear()
            .args(["try", "--json", &format!("{file}:{line}")])
            .args(["--place", "serve", "--lines", "job"])
            .args(["--event", r#"{"state": "blocked"}"#])
            .ended();
        assert_eq!(tried.status.code(), Some(0), "{}", err(&tried));
        let said = out(&tried);
        said.lines().last().expect("a last line").to_owned()
    };
    // Each time as the file writes it. The steps were done once in every case.
    assert_eq!(
        summary(1),
        r#"{"kind": "summary", "rule": "on job", "calls": 1, "units": 10, "held": "2m"}"#
    );
    assert_eq!(
        summary(5),
        r#"{"kind": "summary", "rule": "on job", "calls": 1, "units": 9, "every": "15m"}"#
    );
    assert_eq!(
        summary(9),
        r#"{"kind": "summary", "rule": "on job", "calls": 1, "units": 11, "held": "90s", "every": "1h"}"#
    );
    // A wait in the steps of a rule is none of its modifiers.
    assert_eq!(
        summary(14),
        r#"{"kind": "summary", "rule": "on job", "calls": 1, "units": 6}"#
    );
}

/// What an error is about, and who gave it, on each line that says an error.
#[test]
fn with_json_an_error_says_what_it_is_about_and_who_gave_it() {
    let scratch = Scratch::new("about");
    let rules = scratch.file(
        "rules.cotl",
        "on job when event.state > 1 {\n  out.print \"never\"\n}\n",
    );
    let script = scratch.file(
        "script.cotl",
        r#"action exit(n: int) {
  script.fail "no" status=n
}

action own(n: int) {
  fail {code: "mine", message: f"it was {n}"}
}
"#,
    );
    let bad = scratch.file(
        "bad.cotl",
        "action a() {\n  script.fail \"no\" status=0\n}\n",
    );
    let lines = |words: &[&str]| -> Vec<String> {
        let ended = Command::new(env!("CARGO_BIN_EXE_cotl"))
            .env_clear()
            .args(words)
            .ended();
        out(&ended).lines().map(str::to_owned).collect()
    };
    // Of a rule the first line; else the one before the summary.
    let said = |words: &[&str]| lines(words).into_iter().rev().nth(1).expect("a line");
    let set_off = |event: &str| {
        let at = format!("{rules}:1");
        let place = ["--place", "serve", "--lines", "job"];
        lines(&[&["try", "--json", "--event", event, &at][..], &place].concat()).swap_remove(0)
    };
    let kinds = set_off(r#"{"state": "blocked"}"#);
    assert!(kinds.contains(r#""code": "wrong_kind""#), "{kinds}");
    assert!(kinds.ends_with(r#", "by": "language"}"#), "{kinds}");
    let none = set_off("{}");
    let says =
        r#""the record has no field `state`", "by": "language", "about": {"name": "state"}}"#;
    assert!(none.ends_with(says), "{none}");

    let tried = |name: &str| {
        let at = format!("{script}:{name}");
        said(&["try", "--json", "--assume", "n=300", &at])
    };
    let failure = |line: u32, rest: &str| {
        format!(r#"{{"kind": "failure", {rest}, "file": "{script}", "line": {line}}}"#)
    };
    let status = r#""about": {"why": "range", "name": "status", "in": "script.fail", "given": ["int"], "least": 1, "most": 255}"#;
    let more = r#""code": "bad_arguments", "message": "`status` of `script.fail` is from 1 to 255, and this is 300", "by": "language""#;
    assert_eq!(tried("exit"), failure(2, &format!("{more}, {status}")));
    let own = r#""code": "mine", "message": "it was 300", "by": "script""#;
    assert_eq!(tried("own"), failure(6, own));
    let found = said(&["check", "--json", &bad]);
    assert!(found.ends_with(&format!("{status}}}")), "{found}");
}

#[test]
fn the_effects_of_a_rule_stand_under_its_head() {
    let scratch = Scratch::new("effects");
    let file = scratch.file("hooks.cotl", RULES);
    let effects = tool(&scratch, &["effects"], &[&file]);
    assert_eq!(effects.status.code(), Some(0), "{}", err(&effects));
    let lines: Vec<String> = out(&effects)
        .lines()
        .map(|line| {
            line.rsplit_once("hooks.cotl:")
                .map_or(line, |(_, rest)| rest)
                .to_owned()
        })
        .collect();
    // What the condition reads, by the function that it uses, and what the steps
    // start.
    assert_eq!(
        lines,
        [
            "1: reads: env(\"HOOK_TOKEN\"); in on http.post \"/hooks/deploy\"; at most 1",
            "1: reads: env(\"HOOK_TOKEN\"); in on http.post \"/hooks/deploy\"; at most 1",
            "  by env(\"HOOK_TOKEN\") (line 1), event.headers",
            "7: starts: proc.run [\"git\", \"pull\", \"--ff-only\"] within=30s; in on http.post \"/hooks/deploy\"; at most 1",
            "  by env(\"HOOK_TOKEN\") (line 1), event.headers, event.json.ref",
        ]
    );
}

/// Rules whose condition and steps reach the same use, one with its head on two
/// lines and one whose condition is read again each time round.
const SHARED: &str = r#"fn signed(request) = env("HOOK_TOKEN") != none and request.headers["x-hook-token"] == env("HOOK_TOKEN")

on tick,  # the clock
   http.post "/c" when signed(event) {
  out.print f"signed: {signed(event)}"
}

on tick every 15m when env("ON") == "yes" {
  out.print "tick"
}

on http.post "/d" {
  let status = event.json.status
  return respond(status)
}
"#;

/// A text block has no form on one line, and is written as the text that it is.
#[test]
fn the_condition_of_a_trial_is_one_line_where_it_has_a_text_block() {
    let scratch = Scratch::new("blocks-over-lines");
    let file = scratch.file(
        "job.cotl",
        "on job when event.line != \"\"\"\n  a \\\n  \"b\"\n    c\n  \"\"\"\n    and event.line != f'''  \n    {event.line}\n      {{\"{len(\"\")}\\n}}\n    ''' + f'\n\"{1}' {\n  out.print \"x\"\n}\n",
    );
    let tried = Command::new(env!("CARGO_BIN_EXE_cotl"))
        .env_clear()
        .args(["try", &format!("{file}:1"), "--place", "serve"])
        .args(["--lines", "job", "--event", r#"{"line": "q"}"#])
        .ended();
    assert_eq!(err(&tried), "");
    let said = out(&tried);
    let when = r#"when event.line != "a \"b\"\n  c" and event.line != f"{event.line}\n  {{\"{len("")}\\n}}" + f"\n\"{1}""#;
    assert_eq!(said.lines().nth(1), Some(when), "{said}");
}

#[test]
fn a_rule_is_listed_once_and_named_on_one_line() {
    let scratch = Scratch::new("once");
    let file = scratch.file("hooks.cotl", SHARED);
    let effects = tool(&scratch, &["effects"], &[&file]);
    assert_eq!(effects.status.code(), Some(0), "{}", err(&effects));
    let lines: Vec<String> = out(&effects)
        .lines()
        .map(|line| {
            line.rsplit_once("hooks.cotl:")
                .map_or(line, |(_, rest)| rest)
                .to_owned()
        })
        .collect();
    // The function reads the fact at two places of its text, and the rule uses it in
    // its condition and in its steps: each place once, twice at most. A condition
    // that `every` reads again is one use, with no number of times. What the condition
    // reads decides whether the steps read it once more.
    assert_eq!(
        lines,
        [
            "1: reads: env(\"HOOK_TOKEN\"); in on tick, http.post \"/c\"; at most 2",
            "  by env(\"HOOK_TOKEN\") (line 1), event.headers",
            "1: reads: env(\"HOOK_TOKEN\"); in on tick, http.post \"/c\"; at most 2",
            "  by env(\"HOOK_TOKEN\") (line 1), event.headers",
            "8: reads: env(\"ON\"); in on tick",
            "  by env(\"ON\")",
        ]
    );

    // The head on two lines is one line where a rule is tried.
    let at = format!("{file}:4");
    let event = r#"{"headers": {"x-hook-token": "t"}}"#;
    let tried = tool(
        &scratch,
        &["try"],
        &[&at, "--event", event, "--assume", "env=\"t\""],
    );
    assert_eq!(tried.status.code(), Some(0), "{}", err(&tried));
    let said = out(&tried);
    assert!(
        said.starts_with("on tick, http.post \"/c\": set off\n"),
        "{said}"
    );
}

#[test]
fn a_computed_answer_that_the_event_does_not_take_fails_the_trial() {
    let scratch = Scratch::new("answer");
    let file = scratch.file("hooks.cotl", SHARED);
    let at = format!("{file}:12");
    let tried = |event: &str| tool(&scratch, &["try"], &[&at, "--event", event]);
    let right = tried(r#"{"json": {"status": 204}}"#);
    assert_eq!(
        out(&right),
        "on http.post \"/d\": set off\ngives {answer: \"respond\", status: 204}\nused 10 of 1,000,000 units, 0 of 100 calls\n"
    );
    // The rule is set off, and its run fails: the status says the first.
    let wrong = tried(r#"{"json": {"status": "oops"}}"#);
    assert_eq!(wrong.status.code(), Some(0), "{}", err(&wrong));
    assert_eq!(
        out(&wrong),
        "on http.post \"/d\": set off\nbad_arguments: `status` of the answer `respond` takes an int, and this is a text\nused 11 of 1,000,000 units, 0 of 100 calls\n"
    );
}

#[test]
fn the_examples_of_a_rule_are_worked_out_when_its_file_is_read() {
    let scratch = Scratch::new("examples");
    let holds = format!(
        "{RULES}\
         example {{event: {{headers: {{\"x-hook-token\": \"t\"}}, json: {{ref: \"refs/heads/main\"}}}}, env: \"t\"}} gives [\"proc.run\"]\n\
         example {{event: {{headers: {{\"x-hook-token\": \"t\"}}, json: {{ref: \"refs/heads/dev\"}}}}, env: \"t\"}} gives {{status: 202}}\n\
         example {{event: {{headers: {{}}}}, env: \"t\"}} gives []\n\
         \n\
         on tick every 15m when env(\"ON\") == \"yes\" {{\n  out.print \"tick\"\n}}\n\
         example {{env: \"yes\"}} gives [\"out.print\"]\n\
         example {{env: \"no\"}} gives []\n"
    );
    let file = scratch.file("holds.cotl", &holds);
    let checked = tool(&scratch, &["check"], &[&file]);
    assert_eq!(checked.status.code(), Some(0), "{}", out(&checked));

    let not = format!(
        "{RULES}\
         example {{event: {{headers: {{}}}}, env: \"t\"}} gives [\"proc.run\"]\n\
         example {{event: {{headers: {{\"x-hook-token\": \"t\"}}, json: {{ref: \"refs/heads/main\"}}}}, env: \"t\"}} gives {{status: 500}}\n"
    );
    let file = scratch.file("not.cotl", &not);
    let checked = tool(&scratch, &["check"], &[&file]);
    assert_eq!(checked.status.code(), Some(1));
    let said = out(&checked);
    assert!(
        said.contains(
            ":10:1: error bad_example: the rule `on http.post \"/hooks/deploy\"` is not set off, since its condition fails with `not_there`: the record has no field `x-hook-token`, and the example was to use [\"proc.run\"]"
        ),
        "{said}"
    );
    assert!(
        said.contains(
            ":11:1: error bad_example: the example of the rule `on http.post \"/hooks/deploy\"` gives {answer: \"respond\", status: 200, text: \"in place\"}, and not {status: 500}"
        ),
        "{said}"
    );
}

/// A trial says which event came: the first of the rule, or the one that is assumed,
/// and one that the rule does not name is a wrong use.
#[test]
fn a_trial_says_which_event_came() {
    let scratch = Scratch::new("which");
    let file = scratch.file(
        "clock.cotl",
        "on clock.tick 1h, clock.at \"09:00\" {\n  out.print event_name\n}\n",
    );
    let at = format!("{file}:1");
    let tried = |assume: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_cotl"))
            .env_clear()
            .args(["try", &at, "--place", "serve"])
            .args(assume)
            .ended()
    };
    assert!(out(&tried(&[])).contains(":2: out.print \"clock.tick\"\n"));
    let other = tried(&["--assume", "event_name=\"clock.at\""]);
    assert!(
        out(&other).contains(":2: out.print \"clock.at\"\n"),
        "{}",
        err(&other)
    );
    let wrong = tried(&["--assume", "event_name=\"job\""]);
    assert_eq!(wrong.status.code(), Some(2));
    assert!(
        err(&wrong).starts_with(
            "cotl try: `event_name` is \"job\", and the rule is one on `clock.tick` and `clock.at`"
        ),
        "{}",
        err(&wrong)
    );
}

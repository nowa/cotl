//! The rules of a file as a host sets them off: their heads, their conditions, their
//! runs with `held` and `every`, and the joining of their answers.

use cotl_core::{
    Ahead, Duration, Facts, Failure, FailureCode, Fallible, Files, Host, Loaded, Mode, Needs, Pack,
    Place, Record, Reply, Run, UseError, Used, Value, answer_of, load,
};

/// A pack with events that take answers, as the guards of an agent and a listener
/// would have them.
const GUARD: &str = r#"{
  "pack": "guard",
  "version": 1,
  "facts": [
    {"name": "branch", "type": {"type": "string"}},
    {"name": "ticks", "type": {"type": "integer"}}
  ],
  "actions": [
    {"name": "log.add", "main": "text",
     "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}
  ],
  "events": [
    {"name": "tool.use", "within": 0.05,
     "fields": {"type": "object", "properties": {"tool": {"type": "string"}, "command": {"type": "string"}}},
     "answers": [
       {"name": "deny", "main": "text",
        "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}},
       {"name": "allow"}
     ],
     "combine": ["deny", "allow"]},
    {"name": "http.get", "asked_for": {"type": "string"},
     "fields": {"type": "object"},
     "answers": [
       {"name": "respond", "main": "status",
        "params": {"type": "object",
                   "properties": {"status": {"type": "integer"}, "text": {"type": "string"}},
                   "required": ["status"]}}
     ],
     "combine": "first"},
    {"name": "tick"}
  ]
}"#;

struct NoFiles;

impl Files for NoFiles {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Err(format!("no file `{path}`").into())
    }
}

/// A place of level 2 that mounts the guard, with the calls that are given, or a
/// hundred.
fn host(calls: &str) -> Host {
    let calls = if calls.is_empty() {
        ", \"calls\": 100"
    } else {
        calls
    };
    let place = format!(
        "{{\"place\": \"rules\", \"level\": 2, \"packs\": [\"guard\"], \"units\": 100000{calls}}}"
    );
    let packs = vec![Pack::from_json(GUARD).expect("the pack")];
    Host::new(Place::from_json(&place).expect("the place"), packs).expect("the host")
}

fn loaded(source: &str, limits: &str) -> Loaded {
    load("rules.cotl", source, &host(limits), &mut NoFiles)
        .unwrap_or_else(|findings| panic!("{source}\n{findings:#?}"))
}

/// The facts of the guard: the branch, and a number that a test moves.
struct Desk {
    branch: &'static str,
    ticks: i64,
}

impl Facts for Desk {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        match name {
            "branch" => Ok(Value::text(self.branch)),
            "ticks" => Ok(Value::Int(self.ticks)),
            _ => Err(Failure::new(
                FailureCode::NotThere,
                format!("no fact `{name}`"),
            )),
        }
    }
}

fn desk() -> Desk {
    Desk {
        branch: "main",
        ticks: 0,
    }
}

/// A record, from names and values.
fn record(fields: &[(&str, Value)]) -> Record {
    let mut record = Record::default();
    for (name, value) in fields {
        record.set((*name).into(), value.clone());
    }
    record
}

/// What a run needs next, as a line: a call with its text, a wait, or its end.
fn said(needs: &Needs) -> String {
    match needs {
        Needs::Call { action, args, .. } => match args.get_str("text") {
            Some(Value::Text(text)) => format!("{action} {}", text.as_str()),
            _ => action.to_string(),
        },
        Needs::Wait { time, .. } => format!("wait {}", time.0),
        Needs::Until { limit, .. } => format!("until {}", limit.0),
        Needs::Done(Value::None) => "done".to_owned(),
        Needs::Done(Value::Record(gave)) => match gave.get_str("answer") {
            Some(Value::Text(answer)) => format!("done {}", answer.as_str()),
            _ => "done with a record".to_owned(),
        },
        Needs::Done(_) => "done with a value".to_owned(),
        Needs::Failed(failure) => format!("failed {}", failure.code.as_str()),
        Needs::Stopped => "stopped".to_owned(),
        _ => "something else".to_owned(),
    }
}

/// The number of what a run asked of its host.
fn id_of(needs: &Needs) -> u32 {
    match needs {
        Needs::Call { id, .. } | Needs::Wait { id, .. } | Needs::Until { id, .. } => *id,
        other => panic!("nothing was asked: {other:?}"),
    }
}

/// Goes on with a run, with the answer to what it asked last.
fn go(run: &mut Run, last: Option<(&Needs, Reply)>, desk: &mut Desk) -> Needs {
    let answer = last.map(|(needs, reply)| (id_of(needs), reply));
    run.go(answer, desk, &Ahead(0))
}

#[test]
fn the_heads_of_rules_say_their_events_and_what_a_second_event_does() {
    let loaded = loaded(
        r#"
on tick { log.add "a" }
on http.get "/health", tick mode queue 3 when ticks > 1 { log.add "b" }
on tick mode parallel held 2m every 15m when ticks > 1 { log.add "c" }
on tick mode restart { log.add "d" }
"#,
        "",
    );
    let rules = loaded.rules();
    let lines: Vec<u32> = rules.iter().map(|rule| rule.line).collect();
    assert_eq!(lines, [2, 3, 4, 5]);
    let modes: Vec<Mode> = rules.iter().map(|rule| rule.mode).collect();
    assert_eq!(
        modes,
        [
            Mode::Single,
            Mode::Queue(3),
            Mode::Parallel(10),
            Mode::Restart
        ]
    );
    let events: Vec<&str> = rules[1].events.iter().map(|of| &*of.event).collect();
    assert_eq!(events, ["http.get", "tick"]);
    assert!(
        matches!(&rules[1].events[0].asked, Some(Value::Text(asked)) if asked.as_str() == "/health")
    );
    assert!(rules[1].events[1].asked.is_none());
    assert_eq!(rules[0].said, "on tick");
    assert_eq!(rules[1].said, "on http.get \"/health\", tick");
    assert!(!rules[0].conditional && rules[1].conditional);
    assert!(rules[2].held && rules[2].every);
    assert!(!rules[3].held && !rules[3].every);
    // The actions of the rules are no actions that the file gives.
    assert_eq!(loaded.actions().count(), 0);
    assert!(loaded.start("_rule 0", Record::default()).is_none());
}

/// Whoever sets off an event with answers waits for them. So each has a run of its own where the
/// head names no `mode`, whatever else the rule watches and whether it answers or not.
#[test]
fn a_rule_for_a_question_goes_on_64_times_beside_itself() {
    for (head, mode) in [
        ("on tool.use", Mode::Parallel(64)),
        ("on tick, tool.use", Mode::Parallel(64)),
        ("on tool.use, tick", Mode::Parallel(64)),
        // Both take answers, and none that the other takes.
        ("on tool.use, http.get", Mode::Parallel(64)),
        ("on http.get \"/health\"", Mode::Parallel(64)),
        ("on tool.use held 2m", Mode::Parallel(64)),
        ("on tick", Mode::Single),
        ("on tool.use mode single", Mode::Single),
        ("on tool.use mode restart", Mode::Restart),
        ("on tool.use mode queue 2", Mode::Queue(2)),
        ("on tool.use mode parallel", Mode::Parallel(10)),
        ("on tool.use mode parallel 3", Mode::Parallel(3)),
    ] {
        let loaded = loaded(&format!("{head} when ticks > 1 {{ log.add \"a\" }}\n"), "");
        assert_eq!(loaded.rules()[0].mode, mode, "{head}");
    }
}

#[test]
fn the_head_of_a_rule_is_said_on_one_line() {
    // A head may stand on several lines, with comments between its events.
    let loaded = loaded(
        "on tick,  # the clock\n   http.get   \"/a\\tb\",\n   # and the guard\n   tool.use { log.add \"a\" }\n",
        "",
    );
    let rules = loaded.rules();
    assert_eq!(rules[0].line, 1);
    assert_eq!(rules[0].said, "on tick, http.get \"/a\\tb\", tool.use");
}

#[test]
fn a_rule_with_a_value_answers_where_its_condition_holds() {
    let loaded = loaded(
        r#"
on tool.use when event.tool == "shell" and branch == "main" => deny(f"not on {branch}")
on tool.use => allow()
"#,
        "",
    );
    let shell = record(&[("tool", Value::text("shell"))]);
    let editor = record(&[("tool", Value::text("editor"))]);
    let mut desk = desk();
    assert!(matches!(
        loaded.holds(0, None, &shell, &mut desk, &Ahead(0)),
        Some(Ok(true))
    ));
    assert!(matches!(
        loaded.holds(0, None, &editor, &mut desk, &Ahead(0)),
        Some(Ok(false))
    ));
    // A rule without a condition holds, and a file has no more rules than it writes.
    assert!(matches!(
        loaded.holds(1, None, &editor, &mut desk, &Ahead(0)),
        Some(Ok(true))
    ));
    assert!(
        loaded
            .holds(2, None, &editor, &mut desk, &Ahead(0))
            .is_none()
    );
    assert!(loaded.set_off(2, None, editor.clone()).is_none());

    let mut run = loaded.set_off(0, None, shell).expect("the rule");
    let Needs::Done(gave) = go(&mut run, None, &mut desk) else {
        panic!("the rule gives its value at once");
    };
    let answer = answer_of(&gave).expect("an answer").expect("something");
    assert!(matches!(answer.get_str("answer"), Some(Value::Text(name)) if name.as_str() == "deny"));
    assert!(
        matches!(answer.get_str("text"), Some(Value::Text(text)) if text.as_str() == "not on main")
    );

    let mut run = loaded.set_off(1, None, editor).expect("the rule");
    let Needs::Done(gave) = go(&mut run, None, &mut desk) else {
        panic!("the rule gives its value at once");
    };
    let answer = answer_of(&gave).expect("an answer").expect("something");
    assert_eq!(answer.len(), 1);
}

#[test]
fn a_condition_that_fails_does_not_hold_and_gives_its_failure() {
    let loaded = loaded(
        r#"
on http.get "/x" when event.headers["x-token"] == "t" => respond(200)
"#,
        "",
    );
    let bare = record(&[("path", Value::text("/x"))]);
    let failure = loaded
        .holds(0, None, &bare, &mut desk(), &Ahead(0))
        .expect("the rule")
        .expect_err("the condition fails");
    assert_eq!(failure.code, FailureCode::NotThere);
}

#[test]
fn a_rule_with_steps_uses_actions_and_answers_with_return() {
    let loaded = loaded(
        r#"
on http.get "/x" {
  log.add f"got {event.path}"
  if event.path == "/x" {
    return respond(200, text="ok")
  }
  log.add "not reached"
}
on tick {
  log.add "tick"
}
"#,
        "",
    );
    let mut desk = desk();
    let event = record(&[("path", Value::text("/x"))]);
    let mut run = loaded.set_off(0, None, event).expect("the rule");
    let first = go(&mut run, None, &mut desk);
    assert_eq!(said(&first), "log.add got /x");
    let ended = go(
        &mut run,
        Some((&first, Reply::Gave(Value::None))),
        &mut desk,
    );
    assert_eq!(said(&ended), "done respond");
    let Needs::Done(gave) = ended else {
        unreachable!()
    };
    let answer = answer_of(&gave).expect("an answer").expect("something");
    assert!(matches!(answer.get_str("status"), Some(Value::Int(200))));

    // A run that ends without `return` has answered nothing.
    let mut run = loaded
        .set_off(1, None, Record::default())
        .expect("the rule");
    let first = go(&mut run, None, &mut desk);
    assert_eq!(said(&first), "log.add tick");
    let ended = go(
        &mut run,
        Some((&first, Reply::Gave(Value::None))),
        &mut desk,
    );
    let Needs::Done(gave) = ended else {
        panic!("the run is done");
    };
    assert!(answer_of(&gave).expect("no answer").is_none());
    // What is no answer and not `none` is a failure.
    assert!(answer_of(&Value::Int(3)).is_err());
}

/// How the run of a rule ends for an event, where it asks its host for nothing: as
/// [`said`] has it, and with the message of a failure.
fn ends(loaded: &Loaded, rule: usize, event: Record) -> String {
    let mut run = loaded.set_off(rule, None, event).expect("the rule");
    match go(&mut run, None, &mut desk()) {
        Needs::Failed(failure) => failure.to_string(),
        other => said(&other),
    }
}

#[test]
fn what_a_rule_gives_is_held_to_the_answers_that_its_events_take() {
    // Each answer is computed, so that the reader sees none of it.
    let loaded = loaded(
        r#"
on http.get "/a" {
  let status = event.status
  return respond(status)
}
on http.get "/b" {
  let made = event.made
  return made
}
on tick {
  let made = event.made
  return made
}
on tool.use, http.get "/c" {
  let made = event.made
  return made
}
"#,
        "",
    );
    let gives = |value: Value| record(&[("made", value)]);
    let answer = |fields: &[(&str, Value)]| gives(Value::Record(record(fields)));

    // An argument of an answer is held to its parameter, as one that is written is.
    assert_eq!(
        ends(&loaded, 0, record(&[("status", Value::Int(204))])),
        "done respond"
    );
    assert_eq!(
        ends(&loaded, 0, record(&[("status", Value::text("oops"))])),
        "bad_arguments: `status` of the answer `respond` takes an int, and this is a text"
    );

    // So is a record that is put together: its name, and its fields.
    let right = [
        ("answer", Value::text("respond")),
        ("status", Value::Int(200)),
    ];
    assert_eq!(ends(&loaded, 1, answer(&right)), "done respond");
    assert_eq!(
        ends(&loaded, 1, answer(&[("answer", Value::text("unknown"))])),
        "bad_arguments: the event `http.get` does not take the answer `unknown`: it takes `respond`"
    );
    assert_eq!(
        ends(&loaded, 1, answer(&[("answer", Value::text("respond"))])),
        "bad_arguments: the answer `respond` needs the field `status`"
    );
    let text = [
        ("answer", Value::text("respond")),
        ("status", Value::Int(200)),
        ("text", Value::Int(1)),
    ];
    assert_eq!(
        ends(&loaded, 1, answer(&text)),
        "bad_arguments: `text` of the answer `respond` takes a text, and this is an int"
    );
    // `none` is no answer, and what is neither is no answer of an event that takes one.
    assert_eq!(ends(&loaded, 1, gives(Value::None)), "done");
    assert!(ends(&loaded, 1, gives(Value::Int(5))).starts_with("wrong_kind: a rule answers with"));
    assert!(ends(&loaded, 1, answer(&[("status", Value::Int(200))])).starts_with("wrong_kind: "));

    // An event that takes no answer: a value goes to no one, and an answer is none
    // that it takes.
    assert_eq!(ends(&loaded, 2, gives(Value::Int(5))), "done with a value");
    assert_eq!(
        ends(&loaded, 2, answer(&right)),
        "bad_arguments: the event `tick` does not take the answer `respond`: it takes no answer"
    );

    // Several events: the answers that all of them take.
    assert_eq!(
        ends(&loaded, 3, answer(&right)),
        "bad_arguments: the events `tool.use` and `http.get` do not take the answer `respond`: together they take no answer"
    );
}

#[test]
fn held_waits_before_the_steps_and_ends_with_nothing_done_where_the_condition_holds_no_more() {
    let loaded = loaded(
        r#"
on tick held 2m when ticks < 3 {
  log.add "held"
}
"#,
        "",
    );
    let two_minutes = Duration(120_000_000).0;

    // The time passes with the condition holding: the steps are done.
    let mut desk = desk();
    let mut run = loaded
        .set_off(0, None, Record::default())
        .expect("the rule");
    let waits = go(&mut run, None, &mut desk);
    assert_eq!(said(&waits), format!("until {two_minutes}"));
    // A fact changed, and the condition still holds: the run waits on.
    desk.ticks = 1;
    let still = go(&mut run, Some((&waits, Reply::Go)), &mut desk);
    assert_eq!(said(&still), format!("until {two_minutes}"));
    let call = go(&mut run, Some((&still, Reply::AtLimit)), &mut desk);
    assert_eq!(said(&call), "log.add held");
    let ended = go(&mut run, Some((&call, Reply::Gave(Value::None))), &mut desk);
    assert_eq!(said(&ended), "done");

    // The condition stops holding before the time is over: nothing is done.
    let mut desk = self::desk();
    let mut run = loaded
        .set_off(0, None, Record::default())
        .expect("the rule");
    let waits = go(&mut run, None, &mut desk);
    desk.ticks = 5;
    let ended = go(&mut run, Some((&waits, Reply::Go)), &mut desk);
    assert_eq!(said(&ended), "done");
}

#[test]
fn a_condition_that_fails_while_a_rule_is_held_holds_no_more() {
    // The division fails once `ticks` is 0, with `out_of_range`. No `??` of a text
    // takes that, and the test of a rule does: a condition that fails does not hold,
    // whatever it fails with, and the run ends with nothing done.
    let loaded = loaded(
        r#"
on tick held 2m when 10 / ticks > 1 {
  log.add "held"
}
"#,
        "",
    );
    let mut desk = desk();
    desk.ticks = 1;
    let mut run = loaded
        .set_off(0, None, Record::default())
        .expect("the rule");
    let waits = go(&mut run, None, &mut desk);
    assert_eq!(said(&waits), format!("until {}", Duration(120_000_000).0));
    desk.ticks = 0;
    let ended = go(&mut run, Some((&waits, Reply::Go)), &mut desk);
    assert_eq!(said(&ended), "done");
}

#[test]
fn every_does_the_steps_again_while_the_condition_holds_with_the_calls_of_a_run_anew() {
    let loaded = loaded(
        r#"
on tick every 15m when ticks < 3 {
  log.add "a"
  log.add "b"
}
"#,
        ", \"calls\": 2",
    );
    let quarter = Duration(900_000_000).0;
    let mut desk = desk();
    let mut run = loaded
        .set_off(0, None, Record::default())
        .expect("the rule");
    let mut needs = go(&mut run, None, &mut desk);
    let mut told = Vec::new();
    for _ in 0..12 {
        told.push(said(&needs));
        let reply = match &needs {
            Needs::Call { .. } => Reply::Gave(Value::None),
            // The wait of `every` says to the host what it is.
            Needs::Wait { again, .. } => {
                assert!(*again);
                desk.ticks += 2;
                Reply::Go
            }
            _ => break,
        };
        let last = needs;
        needs = go(&mut run, Some((&last, reply)), &mut desk);
    }
    // Two doings of the steps, each with its two calls, and the place has two calls:
    // after the second wait the condition holds no more.
    let wait = format!("wait {quarter}");
    assert_eq!(
        told,
        [
            "log.add a",
            "log.add b",
            &wait,
            "log.add a",
            "log.add b",
            &wait,
            "done"
        ]
    );
}

#[test]
fn a_run_of_a_rule_is_held_to_the_calls_of_its_place() {
    let loaded = loaded(
        r#"
on tick {
  log.add "a"
  log.add "b"
  log.add "c"
}
"#,
        ", \"calls\": 2",
    );
    let mut desk = desk();
    let mut run = loaded
        .set_off(0, None, Record::default())
        .expect("the rule");
    let first = go(&mut run, None, &mut desk);
    let second = go(
        &mut run,
        Some((&first, Reply::Gave(Value::None))),
        &mut desk,
    );
    let third = go(
        &mut run,
        Some((&second, Reply::Gave(Value::None))),
        &mut desk,
    );
    assert_eq!(said(&third), "failed limit");
}

#[test]
fn the_answers_of_several_rules_are_joined_as_the_pack_says() {
    let host = host("");
    let guard = host.event_named("tool.use").expect("the event");
    let request = host.event_named("http.get").expect("the event");
    assert!(host.event_named("nothing").is_none());
    assert!(guard.takes_answers() && request.takes_answers());
    assert!(!host.event_named("tick").expect("the event").takes_answers());
    assert_eq!(guard.within(), Some(0.05));
    assert_eq!(guard.name(), "tool.use");

    let answer = |name: &str| record(&[("answer", Value::text(name))]);
    let (allow, deny, respond) = (answer("allow"), answer("deny"), answer("respond"));
    // With a list, the answer that stands earliest wins, and of two that gave it the
    // first rule.
    assert_eq!(guard.joined([(0, &allow), (4, &deny), (2, &deny)]), Some(2));
    assert_eq!(guard.joined([(3, &allow), (1, &allow)]), Some(1));
    assert_eq!(guard.joined(std::iter::empty()), None);
    assert!(guard.decides(&deny) && !guard.decides(&allow));
    // With "first", the first rule that answered.
    assert_eq!(request.joined([(5, &respond), (2, &respond)]), Some(2));
    assert!(!request.decides(&respond));
}

#[test]
fn what_a_rule_does_is_not_among_the_pieces_of_a_file() {
    let source = "on tick {\n  log.add \"a tick\"\n}\n\naction note() {\n  log.add \"x\"\n}\n";
    let pieces = loaded(source, "").pieces(&host(""));
    let names: Vec<_> = pieces.iter().map(|piece| piece.action.as_deref()).collect();
    assert_eq!(names, [Some("note")]);
    assert_eq!(pieces[0].uses.len(), 1);
}

/// A rule on several events reads which of them came as `event_name`: in its `when` and
/// in its steps, also behind a wait. A host that says none gives the first of the rule.
#[test]
fn a_rule_reads_the_name_of_the_event_that_set_it_off() {
    let source = r#"
on tool.use, tick when event_name == "tick" {
  log.add event_name
}
on tick, tool.use {
  let event_name = f"own {event_name}"
  log.add event_name
}
"#;
    let loaded = loaded(source, "");
    let none = Record::default();
    let holds = |by| {
        let held = loaded.holds(0, by, &none, &mut desk(), &Ahead(0));
        held.expect("the rule")
            .expect("a condition that holds or not")
    };
    assert!(holds(Some("tick")));
    assert!(!holds(Some("tool.use")));
    assert!(!holds(None));
    let said = |rule, by| {
        let mut run = loaded.set_off(rule, by, none.clone()).expect("the rule");
        match go(&mut run, None, &mut desk()) {
            Needs::Call { args, .. } => match args.get_str("text") {
                Some(Value::Text(text)) => text.as_str().to_owned(),
                other => panic!("{other:?}"),
            },
            other => panic!("the run asked for {other:?}"),
        }
    };
    assert_eq!(said(0, Some("tick")), "tick");
    assert_eq!(said(0, None), "tool.use");
    assert_eq!(said(1, Some("tool.use")), "own tool.use");
    assert_eq!(said(1, None), "own tick");
}

/// The examples of a rule give `event_name` as they give `event`. One that names no
/// event of the rule could never come, and is an error of the file.
#[test]
fn an_example_says_which_event_came() {
    let source = |examples: &str| {
        format!("on tool.use, tick {{\n  log.add event_name\n  return none\n}}\n{examples}")
    };
    let found = |examples: &str| {
        let source = source(examples);
        let bad = loaded(&source, "").examples(&source, &host(""), &Ahead(0));
        let bad: Vec<String> = bad.into_iter().map(|finding| finding.message).collect();
        bad
    };
    assert_eq!(
        found(
            "example {} gives [\"log.add\"]\nexample {event_name: \"tick\"} gives [\"log.add\"]\n"
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        found(
            "example {event_name: \"tock\"} gives [\"log.add\"]\nexample {event_name: 1} gives none\n"
        ),
        [
            "`event_name` is \"tock\", and the rule is one on `tool.use` and `tick`",
            "`event_name` is 1, and the rule is one on `tool.use` and `tick`",
        ]
    );
}

/// What a rule gives stands in its example as the rule writes it, and is the record that
/// it is there: the arguments are held to the answer, and so is what the rule gave.
#[test]
fn an_example_of_a_rule_writes_an_answer_as_the_rule_does() {
    let rule = "on tool.use when event.tool == \"shell\" => deny(\"not here\")\n";
    let bad = |example: &str| -> Vec<String> {
        let source = format!("{rule}{example}\n");
        let bad = loaded(&source, "").examples(&source, &host(""), &Ahead(0));
        bad.into_iter().map(|finding| finding.message).collect()
    };
    let shell = "example {event: {tool: \"shell\"}} gives";
    for gives in [
        "deny(\"not here\")",
        "{answer: \"deny\", text: \"not here\"}",
    ] {
        assert_eq!(bad(&format!("{shell} {gives}")), [""; 0], "{gives}");
    }
    // A second example after the first is one of the rule as well.
    assert_eq!(
        bad(&format!(
            "{shell} deny(text=\"not here\")\n{shell} deny(\"not\" + \" here\")"
        )),
        [""; 0]
    );
    for gives in ["deny(\"nor there\")", "allow()"] {
        let bad = bad(&format!("{shell} {gives}"));
        assert_eq!(bad.len(), 1, "{bad:?}");
        assert!(
            bad[0].starts_with("the example of the rule `on tool.use` gives "),
            "{bad:?}"
        );
    }
    let found = |source: &str| -> Vec<String> {
        let found = cotl_core::check(source, &host(""));
        found
            .iter()
            .map(|one| format!("{} {}", one.code.as_str(), one.message))
            .collect()
    };
    for (gives, says) in [
        (
            "deny(1)",
            "bad_arguments `text` of the answer `deny` takes a text, and this is an int",
        ),
        ("deny()", "bad_arguments the answer `deny` needs `text`"),
        (
            "respond(200)",
            "no_function `respond` is an answer, and stands in a rule on the event `http.get`",
        ),
        // The event is what the example gives, and no name in what follows.
        ("event", "no_fact "),
    ] {
        let found = found(&format!("{rule}{shell} {gives}\n"));
        assert_eq!(found.len(), 1, "{gives}: {found:?}");
        assert!(found[0].starts_with(says), "{gives}: {found:?}");
    }
    // Elsewhere it is no function: in what is given, after an action, and in an example
    // of a value.
    for source in [
        format!("{rule}example {{event: deny(\"x\")}} gives none\n"),
        format!("{rule}example 1 gives deny(\"x\")\n"),
        "action a() { return 1 }\nexample {} gives deny(\"x\")\n".to_owned(),
    ] {
        let found = found(&source);
        assert_eq!(found.len(), 1, "{source}{found:?}");
        assert!(
            found[0].starts_with("no_function `deny` is an answer, and stands in a rule on"),
            "{found:?}"
        );
    }
}

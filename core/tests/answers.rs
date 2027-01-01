//! A run that waits for the answer to a call, written down and made again at a host whose
//! packs may be others by then (RFC 0017, "The language: rules", a call that outlasts
//! its host).

use cotl_core::{
    Ahead, By, Facts, Failure, FailureCode, Fallible, Files, Host, Loaded, Needs, Pack, Place,
    Record, Reply, Run, UseError, Used, Value, Waiting, load,
};

/// The pack of a host that asks a person: what `ask` takes and gives, as JSON.
fn pack(name: &str, params: &str, gives: &str) -> Pack {
    let text = format!(
        r#"{{"pack": "{name}", "version": 1, "actions": [
          {{"name": "ask", "main": "text", "gives": {gives},
            "params": {{"type": "object", "required": ["text"], "properties": {params}}}}},
          {{"name": "note", "main": "text",
            "params": {{"type": "object", "properties": {{"text": {{}}}}}}}}],
         "facts": [{{"name": "lines", "stream": true, "type": {{"type": "string"}}}}],
         "events": [{{"name": "tick"}}]}}"#
    );
    Pack::from_json(&text).expect("the pack")
}

const TEXT: &str = r#"{"text": {"type": "string"}, "most": {"type": "integer"}}"#;
const ANSWER: &str = r#"{"type": "object", "required": ["yes"],
  "properties": {"yes": {"type": "boolean"}, "by": {"type": "string"}}}"#;

struct NoFiles;

impl Files for NoFiles {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Err(format!("no file `{path}`").into())
    }
}

struct Nothing;

impl Facts for Nothing {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        Err(Failure::new(FailureCode::NotThere, name))
    }
}

fn loaded_with(source: &str, pack: Pack) -> Loaded {
    let place = r#"{"place": "desk", "level": 3, "packs": ["NAME"], "keeps": true, "parallel": 4}"#;
    let place = place.replace("NAME", pack.name());
    let place = Place::from_json(&place).expect("the place");
    let host = Host::new(place, vec![pack]).expect("the host");
    load("steps.cotl", source, &host, &mut NoFiles)
        .unwrap_or_else(|findings| panic!("{source}\n{findings:#?}"))
}

fn loaded(source: &str) -> Loaded {
    loaded_with(source, pack("person", TEXT, ANSWER))
}

fn begun(loaded: &Loaded) -> Run {
    loaded.start("main", Record::default()).expect("main")
}

fn goes(run: &mut Run, answer: Option<(u32, Reply)>) -> Needs {
    run.go(answer, &mut Nothing, &Ahead(0))
}

/// What a run asks for or how it ended, in a line, and the number of what it asked.
fn said(needs: Needs) -> (String, u32) {
    match needs {
        Needs::Call {
            id, action, args, ..
        } => (format!("{action} {}", Value::Record(args).written()), id),
        Needs::Wait { id, time, .. } => (format!("wait {}", time.0), id),
        Needs::Done(value) => (format!("done {}", value.written()), 0),
        Needs::Failed(failure) => {
            let at = failure.at.as_ref().map_or(0, |at| at.line);
            (format!("line {at}: {failure}"), 0)
        }
        other => (format!("{other:?}"), 0),
    }
}

fn record(json: &str) -> Value {
    Value::Record(Record::from_json(json, cotl_core::Limits::default()).expect("a record"))
}

/// The run of the action `main` of a file as it is written at its first call.
fn at_its_call(source: &str) -> Record {
    let loaded = loaded(source);
    let mut run = begun(&loaded);
    let needs = goes(&mut run, None);
    assert!(matches!(needs, Needs::Call { .. }), "{needs:?}");
    run.written().expect("it is written at its call")
}

const ASKS: &str = r#"action main() {
  ask "may it?" most=3 retry 2 as said else {
    note f"{failed.code}, final {failed.final}"
    return failed.message
  }
  return if said.yes then "yes" else "no"
}
"#;

#[test]
fn an_answer_that_came_to_another_host_is_handed_over() {
    let written = at_its_call(ASKS);
    let loaded = loaded(ASKS);
    let mut run = loaded.resume(&written).expect("the run");
    let Some(Waiting::Call {
        id,
        action,
        args,
        at,
        ..
    }) = run.waits()
    else {
        panic!("it waits for an answer")
    };
    assert_eq!((&*action, at.line), ("ask", 2));
    assert_eq!(
        Value::Record(args).written(),
        r#"{text: "may it?", most: 3}"#
    );
    // Asked to go on without an answer, it asks for nothing.
    assert_eq!(said(goes(&mut run, None)).0, "Answers");
    assert_eq!(run.calls(), 1);
    let yes = Reply::Gave(record(r#"{"yes": true}"#));
    assert_eq!(said(goes(&mut run, Some((id, yes)))).0, r#"done "yes""#);
}

/// Only a `retry` in the text uses the action again, and it is a second call.
#[test]
fn a_failure_is_tried_again_and_one_that_is_final_is_not() {
    let written = at_its_call(ASKS);
    let loaded = loaded(ASKS);
    let answered = |is_final: bool| {
        let mut run = loaded.resume(&written).expect("the run");
        let mut failure = Failure::new(FailureCode::named("away"), "nobody is there");
        failure.is_final = is_final;
        let (line, id) = said(goes(&mut run, Some((0, Reply::Failed(failure)))));
        (line, id, run)
    };
    let (line, id, mut run) = answered(false);
    assert_eq!(line, r#"ask {text: "may it?", most: 3}"#);
    assert_eq!(run.calls(), 2);
    let no = Reply::Gave(record(r#"{"yes": false}"#));
    assert_eq!(said(goes(&mut run, Some((id, no)))).0, r#"done "no""#);

    // This host asked for the second one itself, and is trusted with its answer.
    let more = r#"{"type": "object", "required": ["yes", "by"],
      "properties": {"yes": {"type": "boolean"}, "by": {}}}"#;
    let by_now = loaded_with(ASKS, pack("person", TEXT, more));
    let mut run = by_now.resume(&written).expect("the run");
    let failure = Failure::new(FailureCode::Failed, "not now");
    let (_, id) = said(goes(&mut run, Some((0, Reply::Failed(failure)))));
    let yes = Reply::Gave(record(r#"{"yes": true}"#));
    assert_eq!(said(goes(&mut run, Some((id, yes)))).0, r#"done "yes""#);

    let (line, id, mut run) = answered(true);
    assert_eq!(line, r#"note {text: "away, final true"}"#);
    let noted = Reply::Gave(Value::None);
    assert_eq!(
        said(goes(&mut run, Some((id, noted)))).0,
        r#"done "nobody is there""#
    );
}

/// Of a call that another host made, `lost` says that nobody can tell whether it was
/// done. It is final, whether the host says so or not: a `retry` might do it twice.
#[test]
fn a_call_of_another_host_that_is_lost_is_not_made_again() {
    let written = at_its_call(ASKS);
    let loaded = loaded(ASKS);
    let lost = || {
        let failure = Failure::new(FailureCode::named("lost"), "nobody can tell");
        assert!(!failure.is_final);
        Reply::Failed(failure)
    };
    let mut run = loaded.resume(&written).expect("the run");
    let (line, _) = said(goes(&mut run, Some((0, lost()))));
    assert_eq!(line, r#"note {text: "lost, final true"}"#);
    // Of a call that this host made itself, it is final where the host says so.
    let mut run = loaded.resume(&written).expect("the run");
    let away = Failure::new(FailureCode::named("away"), "nobody is there");
    let (_, id) = said(goes(&mut run, Some((0, Reply::Failed(away)))));
    let (line, _) = said(goes(&mut run, Some((id, lost()))));
    assert_eq!(line, r#"ask {text: "may it?", most: 3}"#);
}

/// The answer that the host before this one was asked for is held to what the action
/// gives. That of the next element is this host's own.
#[test]
fn the_calls_after_the_one_that_was_kept_are_this_hosts_own() {
    let source = "action main() {\n  ask x each x in [\"a\", \"b\"] as all\n  return all\n}\n";
    let written = at_its_call(source);
    let loaded = loaded(source);
    let mut run = loaded.resume(&written).expect("the run");
    let yes = Reply::Gave(record(r#"{"yes": true}"#));
    let (line, id) = said(goes(&mut run, Some((0, yes))));
    assert_eq!(line, r#"ask {text: "b"}"#);
    let needs = goes(&mut run, Some((id, Reply::Gave(Value::Int(1)))));
    assert_eq!(said(needs).0, "done [{yes: true}, 1]");
}

/// The pack may be another by the time that the answer comes. One that is not what the
/// action gives by now fails the step where the call stands, and no `retry` asks again.
#[test]
fn an_answer_is_held_to_what_the_action_gives_by_now() {
    let written = at_its_call(ASKS);
    let more = r#"{"type": "object", "required": ["yes", "by"],
      "properties": {"yes": {"type": "boolean"}, "by": {"enum": ["key", "pointer"]}}}"#;
    let cases = [
        // The answer, what the action gives by now, and what the step fails with.
        (
            record(r#"{"yes": true}"#),
            more,
            "the answer to `ask` needs the field `by`",
        ),
        (
            record(r#"{"yes": true, "by": "voice"}"#),
            more,
            "`by` of the answer to `ask` is one of the values that its schema names, and this is none of them",
        ),
        (
            Value::text("yes"),
            ANSWER,
            "the answer to `ask` takes a record, and this is a text",
        ),
        (
            Value::None,
            ANSWER,
            "the answer to `ask` takes a record, and this is `none`",
        ),
    ];
    for (answer, gives, message) in cases {
        let by_now = loaded_with(ASKS, pack("person", TEXT, gives));
        let mut run = by_now.resume(&written).expect("the run");
        let (line, id) = said(goes(&mut run, Some((0, Reply::Gave(answer)))));
        assert_eq!(
            line, r#"note {text: "wrong_kind, final true"}"#,
            "{message}"
        );
        let end = said(goes(&mut run, Some((id, Reply::Gave(Value::None))))).0;
        assert_eq!(end, format!("done {}", Value::text(message).written()));
    }
    // Without an `else` the run fails with it, and the failure names the line of the call.
    let plain = "action main() {\n  let one = 1\n  ask \"may it?\" as said\n  return said.yes\n}\n";
    let loaded = loaded(plain);
    let mut run = loaded.resume(&at_its_call(plain)).expect("the run");
    let needs = goes(&mut run, Some((0, Reply::Gave(Value::Int(1)))));
    let Needs::Failed(failure) = needs else {
        panic!("{needs:?}")
    };
    assert_eq!(
        (failure.code.as_str(), failure.by, failure.is_final),
        ("wrong_kind", By::Language, true)
    );
    assert_eq!(failure.at.as_ref().map(|at| at.line), Some(3));
}

/// A run whose call the host could not begin with these arguments, or would begin as
/// another action, is not made again.
#[test]
fn a_call_is_held_to_the_action_that_stands_there_by_now() {
    let between = {
        let source = ASKS.replace("retry 2", "retry 2 wait 1s");
        let loaded = loaded(&source);
        let mut run = begun(&loaded);
        let (_, id) = said(goes(&mut run, None));
        let failure = Failure::new(FailureCode::Failed, "not now");
        let (line, _) = said(goes(&mut run, Some((id, Reply::Failed(failure)))));
        assert_eq!(line, "wait 1000000");
        (source, run.written().expect("it waits for a time"))
    };
    for (source, written) in [(ASKS.to_owned(), at_its_call(ASKS)), between] {
        let refused = |pack: Pack| {
            let by_now = loaded_with(&source, pack);
            let why = by_now.resume(&written).expect_err("it is refused");
            why.to_string()
        };
        let more = r#"{"text": {"type": "string"}, "most": {"type": "integer"}, "to": {}}"#;
        assert!(
            loaded_with(&source, pack("person", more, ANSWER))
                .resume(&written)
                .is_ok(),
            "an argument more that may be left out changes nothing"
        );
        assert_eq!(
            refused(pack("people", TEXT, ANSWER)),
            "the call is of `ask` of the pack `person`, and there is `ask` of the pack `people` by now"
        );
    }
    // An argument that was computed, and that the action takes no more.
    let source = "action main() {\n  let words = [\"may it?\", 7]\n  for word in words {\n    ask words[0] most=words[1] as said\n  }\n}\n";
    let written = at_its_call(source);
    let small = r#"{"text": {"type": "string"}, "most": {"type": "integer", "maximum": 5}}"#;
    let why = loaded_with(source, pack("person", small, ANSWER))
        .resume(&written)
        .expect_err("it is refused");
    let why = why.to_string();
    assert!(
        why.starts_with(
            "a call has arguments that its action does not take any more: `most` of `ask`"
        ),
        "{why}"
    );
}

/// Once the call has failed for good, the block after its `else` waits. What the action
/// takes by now is nothing to it.
#[test]
fn a_call_that_is_done_with_is_held_to_nothing() {
    let source = "action main() {\n  let words = [\"may it?\", 7]\n  ask words[0] most=words[1] else {\n    wait 1s\n    note failed.message\n  }\n}\n";
    let first = loaded(source);
    let mut run = begun(&first);
    let (_, id) = said(goes(&mut run, None));
    let failure = Failure::new(FailureCode::Failed, "no");
    assert_eq!(
        said(goes(&mut run, Some((id, Reply::Failed(failure))))).0,
        "wait 1000000"
    );
    let written = run.written().expect("it waits for a time");
    let small = r#"{"text": {"type": "string"}, "most": {"type": "integer", "maximum": 5}}"#;
    let mut run = loaded_with(source, pack("people", small, ANSWER))
        .resume(&written)
        .expect("the run");
    let (line, _) = said(goes(&mut run, Some((0, Reply::Go))));
    assert_eq!(line, r#"note {text: "no"}"#);
}

/// A run is written at one call that stands alone, and nowhere else.
#[test]
fn a_run_is_written_at_one_call_alone() {
    let cases = [
        ("ask \"a\"", true),
        ("ask x each x in [\"a\", \"b\"]", true),
        ("for x in [\"a\", \"b\"] { ask x }", true),
        ("if true { ask \"a\" }", true),
        ("inner \"a\"", true),
        // By the text, and not by how many there are in the list this time.
        ("ask x each x in [\"a\"] concurrent 1", false),
        ("ask x each x in [\"a\", \"b\"] concurrent 2", false),
        ("inner x each x in [\"a\"] concurrent 1", false),
        ("inner x each x in [\"a\"] parallel 1", false),
    ];
    for (step, is_written) in cases {
        let source =
            format!("action inner(x: text) {{ ask x }}\n\naction main() {{\n  {step}\n}}\n");
        let loaded = loaded(&source);
        let mut run = begun(&loaded);
        let needs = goes(&mut run, None);
        assert!(matches!(needs, Needs::Call { .. }), "{step}: {needs:?}");
        assert_eq!(run.written().is_some(), is_written, "{step}");
        // It is the same once the host has asked whether there is more.
        if is_written {
            assert!(matches!(goes(&mut run, None), Needs::Answers), "{step}");
            assert!(run.written().is_some(), "{step}");
        }
    }
}

#[test]
fn a_run_is_not_written_at_a_deferred_call_or_in_a_stream() {
    let deferred = loaded("action main() {\n  defer { ask \"tidy\" }\n  note \"a\"\n}\n");
    let mut run = begun(&deferred);
    let (line, id) = said(goes(&mut run, None));
    assert_eq!(line, r#"note {text: "a"}"#);
    // What is put off still lies ahead of the run, and follows from the text.
    let written = run.written().expect("one call alone");
    assert!(deferred.resume(&written).is_ok());
    let needs = goes(&mut run, Some((id, Reply::Gave(Value::None))));
    assert!(matches!(needs, Needs::Call { deferred: true, .. }));
    assert!(run.written().is_none());

    let stream = loaded("action main() {\n  for line in lines { ask line }\n}\n");
    let mut run = begun(&stream);
    let needs = goes(&mut run, None);
    let Needs::Next { id, .. } = needs else {
        panic!("{needs:?}")
    };
    assert!(run.written().is_none());
    let needs = goes(&mut run, Some((id, Reply::Gave(Value::text("a")))));
    assert!(matches!(needs, Needs::Call { .. }), "{needs:?}");
    assert!(run.written().is_none());
}

/// A host that ends asks nothing of a run that it wrote down. One that ends such a run
/// for good answers what it waited for, and its deferred steps are done.
#[test]
fn a_run_that_was_made_again_at_a_call_is_ended() {
    let source =
        "action main() {\n  defer { note \"tidy\" }\n  ask \"may it?\"\n  note \"after\"\n}\n";
    let written = at_its_call(source);
    let loaded = loaded(source);
    let mut run = loaded.resume(&written).expect("the run");
    let needs = run.end(&mut Nothing, &Ahead(0));
    let (line, id) = said(needs);
    let (line, id) = match line.as_str() {
        // The run looks at its end once what it awaited is answered.
        "Answers" => {
            let gone = Failure::new(FailureCode::Refused, "the run was ended");
            said(goes(&mut run, Some((0, Reply::Failed(gone)))))
        }
        _ => (line, id),
    };
    assert_eq!(line, r#"note {text: "tidy"}"#);
    assert!(run.written().is_none(), "a run that is being ended");
    let needs = goes(&mut run, Some((id, Reply::Gave(Value::None))));
    assert!(matches!(needs, Needs::Stopped), "{needs:?}");
}

/// The actions of a run that is made again stand as deep inside one another as the place
/// lets them, and no deeper: the place says it, and not the default.
#[test]
fn a_run_is_made_again_as_deep_as_its_place_lets_it_stand() {
    const DOWN: &str = "action down(n: int) {\n  if n > 1 { down n - 1 } else { wait 1s }\n}\naction main(n: int) { down n }\n";
    let at_depth = |depth: u32| {
        let place = format!(
            r#"{{"place": "desk", "level": 3, "packs": [], "keeps": true, "limits": {{"depth": {depth}}}}}"#
        );
        let place = Place::from_json(&place).expect("the place");
        let host = Host::new(place, Vec::new()).expect("the host");
        load("steps.cotl", DOWN, &host, &mut NoFiles).expect("the file")
    };
    // `main` stands around so many uses of `down`.
    let waiting = |loaded: &Loaded, inside: i64| {
        let mut args = Record::default();
        args.set("n".into(), Value::Int(inside));
        let mut run = loaded.start("main", args).expect("main");
        let (line, _) = said(goes(&mut run, None));
        (line, run)
    };
    let high = at_depth(100);
    for inside in [1, 62, 63, 64, 80, 99] {
        let (line, run) = waiting(&high, inside);
        assert_eq!(line, "wait 1000000", "{inside} inside");
        let written = run.written().expect("it waits");
        let mut again = high.resume(&written).expect("as deep as it stood");
        let Some(Waiting::Time { id, .. }) = again.waits() else {
            panic!("it waits for a time")
        };
        let ended = said(goes(&mut again, Some((id, Reply::Go)))).0;
        assert_eq!(ended, "done none", "{inside} inside");
        // A place that lets less stand inside one another does not take it up.
        for depth in [16, 64] {
            let by_now = at_depth(depth).resume(&written);
            assert_eq!(
                by_now.is_ok(),
                inside < i64::from(depth),
                "{inside} at {depth}"
            );
            if let Err(why) = by_now {
                let why = why.to_string();
                assert!(why.contains(&format!("{depth} deep at most here")), "{why}");
            }
        }
    }
    let (line, _) = waiting(&high, 100);
    assert!(line.contains("more than 100 deep"), "{line}");
}

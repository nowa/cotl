//! A host of rules that is fed lines inside the process (RFC 0019, "Verification"):
//! what it says to its source and on its standard error, with no program, no signal
//! and no time.

use cotl_core::Pack;
use cotl_run::{FedError, fed, shown};

/// The pack of a guard: an event whose answers are joined by their names, one that
/// takes none, and an action.
const GUARD: &str = r#"{
  "pack": "guard",
  "version": 3,
  "actions": [
    {"name": "note.add", "main": "text", "effect": ["writes"],
     "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}
  ],
  "events": [
    {"name": "tool.use", "within": 3,
     "fields": {"type": "object"},
     "answers": [
       {"name": "deny", "main": "text",
        "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}},
       {"name": "allow"}
     ],
     "combine": ["deny", "allow"]},
    {"name": "tick", "fields": {"type": "object"}}
  ]
}"#;

const RULES: &str = r#"on tool.use when event.command == "push" {
  defer { note.add "after" }
  note.add "seen"
  return deny("not on main")
}

on tool.use when event.n > 1 => allow()

on tick {
  note.add "tick"
  wait 1h
  note.add "never"
}
"#;

#[test]
fn a_host_that_is_fed_says_the_watches_the_calls_and_the_answers() {
    let pack = Pack::from_json(GUARD).expect("the pack");
    let lines = [
        r#"{"kind": "event", "event": "a1", "name": "tool.use", "fields": {"command": "push"}}"#,
        r#"{"kind": "done", "call": 1}"#,
        "no line of the protocol",
        r#"{"kind": "done", "call": 2}"#,
        r#"{"kind": "event", "name": "tick", "fields": {}}"#,
        r#"{"kind": "event", "event": 7, "name": "tool.use", "fields": {"n": 2}}"#,
    ];
    let fed = fed(RULES, &pack, &lines).expect("the rules are read");
    assert_eq!(
        fed.said,
        [
            r#"{"kind": "watches", "watches": [{"watch": 1, "name": "tool.use"}, {"watch": 2, "name": "tick"}]}"#,
            r#"{"kind": "call", "call": 1, "do": "note.add", "with": {"text": "seen"}, "event": "a1"}"#,
            r#"{"kind": "call", "call": 2, "do": "note.add", "with": {"text": "after"}, "event": "a1"}"#,
            r#"{"kind": "answer", "event": "a1", "answer": "deny", "with": {"text": "not on main"}, "failed": 1}"#,
            r#"{"kind": "call", "call": 3, "do": "note.add", "with": {"text": "tick"}}"#,
            r#"{"kind": "answer", "event": 7, "answer": "allow", "with": {}, "failed": 1}"#,
        ],
        "{:#?}",
        fed.said
    );
    // The condition of the second rule fails for the first event, and for the third
    // too, where the first rule's does: each is told once in a while, as the object
    // of `--json`, with what the source calls the event. The line that is no line of
    // the protocol is something of the host. The source never said what became of
    // the third call: when its output ends, the call fails, and its run with it.
    assert_eq!(
        fed.told,
        [
            r#"{"kind": "run", "file": "rules.cotl", "line": 7, "event": "a1", "ended": "failed", "code": "not_there", "message": "the record has no field `n`", "by": "language", "about": {"name": "n"}}"#,
            r#"{"kind": "host", "message": "a line of the source is passed over: the line is no object of JSON: the text is no JSON: this begins no value of JSON (at byte 0)"}"#,
            r#"{"kind": "run", "file": "rules.cotl", "line": 1, "event": 7, "ended": "failed", "code": "not_there", "message": "the record has no field `command`", "by": "language", "about": {"name": "command"}}"#,
            r#"{"kind": "run", "file": "rules.cotl", "line": 10, "ended": "failed", "code": "refused", "message": "the output of the source ended before it said what became of the call", "by": "host"}"#,
        ],
        "{:#?}",
        fed.told
    );
}

#[test]
fn rules_with_an_error_are_told_and_a_host_that_is_fed_uses_nothing_else() {
    let pack = Pack::from_json(GUARD).expect("the pack");
    // The place of such a host mounts the pack of its source alone.
    let refused = fed("on tick {\n  proc.run [\"true\"]\n}\n", &pack, &[]);
    let Err(FedError::Rules(why)) = refused else {
        panic!("an error of the rules: {refused:?}");
    };
    assert_eq!(why.len(), 1, "{why:?}");
    assert!(why[0].is_error(), "{why:?}");
    assert_eq!((why[0].start.line, why[0].start.column), (2, 3), "{why:?}");
    let refused = fed("use \"other.cotl\" as other\n", &pack, &[]);
    let Err(why @ FedError::Rules(_)) = refused else {
        panic!("an error of the rules: {refused:?}");
    };
    assert!(why.to_string().contains("reads no file"), "{why}");
    // The error says each of its findings as a host shows it, of the file
    // `rules.cotl`, and a line feed between two.
    let two = "on tick {\n  proc.run [\"true\"]\n  file.read \"a\"\n}\n";
    let why = fed(two, &pack, &[]).expect_err("two errors of the rules");
    let FedError::Rules(found) = &why else {
        panic!("two errors of the rules: {why:?}");
    };
    let [first, second] = found.as_slice() else {
        panic!("two errors of the rules: {found:?}");
    };
    assert_eq!((first.start.line, second.start.line), (2, 3));
    assert_eq!(
        why.to_string(),
        format!(
            "{}\n{}",
            shown("rules.cotl", first),
            shown("rules.cotl", second)
        )
    );
    assert!(
        why.to_string().starts_with("rules.cotl:2:3: error "),
        "{why}"
    );
    // A warning of the rules is none of their errors.
    let warned = "on tick {\n  note.add '\\n'\n  proc.run [\"true\"]\n}\n";
    let Err(FedError::Rules(found)) = fed(warned, &pack, &[]) else {
        panic!("an error of the rules");
    };
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].start.line, 3, "{found:?}");
    // A pack that is no source of the place is told as the place tells it. One
    // that names an event of the clock is such a pack: a host that is fed has no
    // clock, and no rule of it asks the clock for anything.
    for name in ["clock.tick", "clock.at"] {
        let clock = cotl_run::lines_pack(name).expect("a name of an event");
        let refused = fed(RULES, &clock, &[]);
        let Err(why @ FedError::Place(_)) = refused else {
            panic!("a pack that names `{name}`: {refused:?}");
        };
        assert!(std::error::Error::source(&why).is_none());
    }
    // With no line, the host says the watches and nothing else.
    let fed = fed(RULES, &pack, &[]).expect("the rules are read");
    assert_eq!(fed.said.len(), 1);
    assert!(fed.told.is_empty());
}

/// The pack of a camera: what it says and what it is told has bytes, which are a text in
/// base64 on the lines.
const CAMERA: &str = r#"{
  "pack": "cam",
  "version": 1,
  "actions": [
    {"name": "cam.show", "main": "picture", "effect": ["writes"],
     "gives": {"type": "string", "contentEncoding": "base64"},
     "params": {"type": "object", "required": ["picture"], "properties": {
       "picture": {"type": "string", "contentEncoding": "base64"}, "more": {}}}}
  ],
  "events": [
    {"name": "cam.seen", "within": 3,
     "asked_for": {"type": "string", "contentEncoding": "base64"},
     "fields": {"type": "object", "properties": {
       "data": {"type": ["string", "null"], "contentEncoding": "base64"},
       "parts": {"type": "array", "items": {"type": "string", "contentEncoding": "base64"}}}},
     "answers": [{"name": "keep", "main": "head",
       "params": {"type": "object", "properties": {"head": {"type": "string", "contentEncoding": "base64"}}}}],
     "combine": "first"}
  ]
}"#;

#[test]
fn bytes_are_a_text_in_base64_on_the_lines_and_bytes_in_the_rules() {
    let pack = Pack::from_json(CAMERA).expect("the pack");
    let rules = r#"on cam.seen x"ff d8" when event.data != none and event.data starts x"89 50" {
  cam.show event.data + x"00" as shown
  return keep(slice(shown, 0, 1))
}
"#;
    let event = |id: u32, fields: &str| {
        format!(
            r#"{{"kind": "event", "event": {id}, "name": "cam.seen", "watches": [1], "fields": {fields}}}"#
        )
    };
    let lines = [
        event(1, r#"{"data": "iVBORw=="}"#),
        r#"{"kind": "done", "call": 1, "gives": "+/8="}"#.to_owned(),
        // What a call gives is no base64: the call fails.
        event(2, r#"{"data": "iVBORw=="}"#),
        r#"{"kind": "done", "call": 2, "gives": "no"}"#.to_owned(),
        // A field of an event is none: no rule has the event.
        event(3, r#"{"data": "iVBORw"}"#),
        event(4, r#"{"data": null, "parts": ["AA==", "A"]}"#),
        event(5, r#"{"data": null, "parts": ["AA=="]}"#),
    ];
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let fed = fed(rules, &pack, &lines).expect("the rules are read");
    assert_eq!(
        fed.said,
        [
            r#"{"kind": "watches", "watches": [{"watch": 1, "name": "cam.seen", "asked": "/9g="}]}"#,
            r#"{"kind": "call", "call": 1, "do": "cam.show", "with": {"picture": "iVBORwA="}, "event": 1}"#,
            r#"{"kind": "answer", "event": 1, "answer": "keep", "with": {"head": "+w=="}}"#,
            r#"{"kind": "call", "call": 2, "do": "cam.show", "with": {"picture": "iVBORwA="}, "event": 2}"#,
            r#"{"kind": "answer", "event": 2, "failed": 1}"#,
            r#"{"kind": "answer", "event": 3, "refused": true}"#,
            r#"{"kind": "answer", "event": 4, "refused": true}"#,
            r#"{"kind": "answer", "event": 5}"#,
        ],
        "{:#?}",
        fed.said
    );
    let of = "and the pack says that it is bytes, a text in base64";
    let is = "is a text that is no base64";
    let event = "an event `cam.seen` of the source is refused:";
    assert_eq!(fed.told.len(), 2, "{:#?}", fed.told);
    assert!(
        fed.told[0].contains(&format!(
            r#""code": "bad_input", "message": "what came {is}, {of}""#
        )),
        "{}",
        fed.told[0]
    );
    // The second of an event of that name comes once in a while.
    assert_eq!(
        fed.told[1],
        format!(r#"{{"kind": "host", "message": "{event} `data` {is}, {of}"}}"#)
    );
}

/// Bytes where the pack says nothing of them have no place in JSON.
#[test]
fn bytes_that_the_pack_does_not_speak_of_are_not_told() {
    let pack = Pack::from_json(CAMERA).expect("the pack");
    let rules = "on cam.seen {\n  cam.show x\"01\" more=[x\"02\"] else { return keep(utf8.encode(failed.code)) }\n}\n";
    let line = r#"{"kind": "event", "event": 1, "name": "cam.seen", "fields": {}}"#;
    let fed = fed(rules, &pack, &[line]).expect("the rules are read");
    assert_eq!(
        fed.said[1..],
        [
            r#"{"kind": "answer", "event": 1, "answer": "keep", "with": {"head": "d3Jvbmdfa2luZA=="}}"#
        ],
        "{:#?}",
        fed.said
    );
}

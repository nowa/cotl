use super::*;
use crate::json::Json;
use crate::pack::Limits;
use crate::time::Ahead;
use crate::value::{Duration, Time};

/// A pack with one action, whose `params` and `gives` are these.
fn pack(params: &str, gives: &str) -> Result<Pack, DataError> {
    Pack::from_json(&format!(
        r#"{{"pack": "img", "actions": [{{"name": "img.read", "effect": [],
             "params": {{"type": "object", "properties": {params}}}, "gives": {gives}}}]}}"#
    ))
}

/// The schema of what an action gives.
fn schema(text: &str) -> Schema {
    pack("{}", text).expect(text).actions[0].gives.clone()
}

fn read(text: &str) -> Value {
    Value::from_json(text, Limits::default()).expect(text)
}

fn as_json(value: &Value) -> Result<String, FailureCode> {
    let written = value.to_json(&Ahead(0), Limits::default());
    written.map_err(|failure| failure.code)
}

const BYTES: &str = r#"{"type": "string", "contentEncoding": "base64"}"#;

#[test]
fn a_schema_says_what_is_bytes() {
    let or_none = r#"{"type": ["string", "null"], "contentEncoding": "base64"}"#;
    for (text, kinds) in [
        (BYTES, Kinds::BYTES),
        (or_none, Kinds::BYTES.with(Kinds::NULL)),
        // Of alternatives it is read as the type is.
        (
            &format!(r#"{{"anyOf": [{BYTES}, {{"type": "null"}}]}}"#),
            Kinds::BYTES.with(Kinds::NULL),
        ),
        (
            &format!(r#"{{"oneOf": [{{"type": "string"}}, {BYTES}]}}"#),
            Kinds::BYTES.with(Kinds::STRING),
        ),
        // Without the type it says of a text what it says, and nothing of the rest.
        (
            r#"{"contentEncoding": "base64"}"#,
            Kinds::ANY.without(Kinds::STRING),
        ),
        (
            r#"{"enum": ["aGk="], "contentEncoding": "base64"}"#,
            Kinds::BYTES,
        ),
        // A text in another encoding stays one, and a number has none.
        (
            r#"{"type": "string", "contentEncoding": "base32"}"#,
            Kinds::STRING,
        ),
        (
            r#"{"type": "integer", "contentEncoding": "base64"}"#,
            Kinds::INTEGER,
        ),
    ] {
        assert_eq!(schema(text).kinds(), kinds, "{text}");
    }
    assert!(schema(BYTES).is_bytes() && schema(or_none).is_bytes());
    for text in ["{}", r#"{"type": "string"}"#, r#"{"type": "null"}"#] {
        assert!(!schema(text).is_bytes(), "{text}");
    }
    // What is held is told as nothing, and another encoding as a word that is not.
    let not_held = |text: &str| {
        let pack = pack("{}", text).expect(text);
        let words = pack.not_held().into_iter();
        words.map(|of| (of.at, of.word)).collect::<Vec<_>>()
    };
    assert_eq!(not_held(BYTES), []);
    assert_eq!(not_held(&format!(r#"{{"anyOf": [{BYTES}]}}"#)), []);
    for (text, at) in [
        (
            r#"{"type": "string", "contentEncoding": "base32"}"#,
            "actions[0].gives",
        ),
        (
            r#"{"anyOf": [{"type": "string", "contentEncoding": "7bit"}]}"#,
            "actions[0].gives.anyOf[0]",
        ),
    ] {
        let word = (at.to_owned(), "contentEncoding".to_owned());
        assert_eq!(not_held(text), [word], "{text}");
    }
}

#[test]
fn bytes_come_and_go_as_base64() {
    let of = schema(&format!(
        r#"{{"type": "object", "properties": {{
              "data": {BYTES},
              "note": {{"type": "string"}},
              "at": {{"type": "string", "format": "date-time"}},
              "parts": {{"type": "array", "items": {{"type": "object",
                "properties": {{"it": {{"type": ["string", "null"], "contentEncoding": "base64"}}}}}}}}}}}}"#
    ));
    let text = r#"{"data": "iVBORw==", "note": "aGk=", "at": "2026-12-30T01:00:00Z", "parts": [{"it": ""}, {"it": null}, {"it": "+/8="}]}"#;
    let mut wanted = Record::default();
    wanted.set("data".into(), Value::bytes(vec![0x89, 0x50, 0x4e, 0x47]));
    wanted.set("note".into(), Value::text("aGk="));
    let at = Time::parse("2026-12-30T01:00:00Z").expect("a time");
    wanted.set("at".into(), Value::Time(at));
    let part = |it: Value| {
        let mut part = Record::default();
        part.set("it".into(), it);
        Value::Record(part)
    };
    let parts = [
        Value::bytes(Vec::new()),
        Value::None,
        Value::bytes(vec![0xfb, 0xff]),
    ];
    wanted.set(
        "parts".into(),
        Value::list(parts.into_iter().map(part).collect()),
    );
    let wanted = Value::Record(wanted);

    let given = read(text);
    let came = of.read_wire(given.clone()).expect("it is base64");
    assert_eq!(came.written(), wanted.written());
    // What the host was given stays as it was, also where it holds it itself.
    assert_eq!(given.written(), read(text).written());

    // JSON has none of them, and what goes has their text.
    assert_eq!(as_json(&came), Err(FailureCode::WrongKind));
    let gone = of.to_wire(&came);
    assert_eq!(as_json(&gone).as_deref(), Ok(text));
    assert_eq!(came.written(), wanted.written());
}

#[test]
fn what_is_no_base64_does_not_stay_a_text() {
    let of = schema(&format!(
        r#"{{"type": "object", "properties": {{"data": {BYTES},
              "files": {{"type": "array", "items": {{"type": "object",
                "properties": {{"data": {BYTES}}}}}}}}}}}"#
    ));
    let none = "is a text that is no base64, and the pack says that it is bytes, a text in base64";
    for (given, what) in [
        // Its padding is left out, it has a line end, and it is of the other alphabet.
        (r#"{"data": "iVBORw"}"#, format!("`data` {none}")),
        (r#"{"data": "iVBO\nRw=="}"#, format!("`data` {none}")),
        (r#"{"data": "-_8="}"#, format!("`data` {none}")),
        (
            r#"{"files": [{"data": ""}, {"data": "?"}]}"#,
            format!("`files[1].data` {none}"),
        ),
        (
            r#"{"data": 5}"#,
            "`data` is an int, and the pack says that it is bytes, a text in base64".to_owned(),
        ),
    ] {
        let failure = of.read_wire(read(given)).expect_err(given);
        assert_eq!(
            (failure.code, &*failure.message),
            (FailureCode::BadInput, &*what),
            "{given}"
        );
    }
    let failure = schema(BYTES)
        .read_wire(read("\"?\""))
        .expect_err("no base64");
    assert_eq!(failure.message, format!("what came {none}"));
}

#[test]
fn bytes_that_no_schema_speaks_of_do_not_go() {
    let bytes = || Value::bytes(vec![1]);
    for text in ["{}", r#"{"type": "array"}"#, r#"{"type": "object"}"#] {
        let gone = schema(text).to_wire(&bytes());
        assert_eq!(as_json(&gone), Err(FailureCode::WrongKind), "{text}");
    }
    // A text there stays one, whatever it is.
    let came = schema("{}").read_wire(read("\"aGk=\"")).expect("a text");
    assert_eq!(came.written(), "\"aGk=\"");
    // A duration is a number in JSON as before.
    let gone = schema(r#"{"type": "number"}"#).to_wire(&Value::Duration(Duration(1_500_000)));
    assert_eq!(as_json(&gone).as_deref(), Ok("1.5"));
}

#[test]
fn a_pack_of_a_program_has_one_place_for_each() {
    let both = format!(r#"{{"anyOf": [{{"type": "string"}}, {BYTES}]}}"#);
    let at = |params: &str, gives: &str| {
        let pack = pack(params, gives).expect("a host of its own may say so");
        pack.for_wire().err().map(|error| error.at)
    };
    assert_eq!(at("{}", "{}"), None);
    assert_eq!(
        at(
            &format!(r#"{{"b": {BYTES}, "t": {{"type": "string"}}}}"#),
            BYTES
        ),
        None
    );
    assert_eq!(
        at(&format!(r#"{{"it": {both}}}"#), "{}").as_deref(),
        Some("actions[0].params.properties.it")
    );
    assert_eq!(
        at("{}", &format!(r#"{{"type": "array", "items": {both}}}"#)).as_deref(),
        Some("actions[0].gives.items")
    );
    let event = Pack::from_json(&format!(
        r#"{{"pack": "p", "events": [{{"name": "came", "fields": {{"type": "object", "properties": {{"a": {BYTES}}}}},
             "answers": [{{"name": "keep"}}, {{"name": "say", "params": {{"type": "object", "properties": {{"it": {both}}}}}}}]}}]}}"#
    ));
    let error = event
        .expect("a pack")
        .for_wire()
        .expect_err("it takes both");
    assert_eq!(error.at, "events[0].answers[1].params.properties.it");
    let asked = |asked_for: &str| {
        let pack = Pack::from_json(&format!(
            r#"{{"pack": "p", "events": [{{"name": "came", "asked_for": {asked_for}}}]}}"#
        ));
        pack.expect("a pack").for_wire().err().map(|error| error.at)
    };
    assert_eq!(asked(BYTES), None);
    assert_eq!(asked(&both).as_deref(), Some("events[0].asked_for"));
}

#[test]
fn the_values_that_a_schema_of_bytes_names_are_in_base64() {
    let of = schema(r#"{"type": "string", "contentEncoding": "base64", "enum": ["aGk=", "AA=="]}"#);
    assert_eq!(
        ***of.one_of.as_ref().unwrap(),
        [Json::Text("aGk=".into()), Json::Text("AA==".into())]
    );
    let fits = |value: Value| of.refuses(&value, crate::Taker::Named("it")).is_none();
    assert!(fits(Value::bytes(b"hi".to_vec())) && fits(Value::bytes(vec![0])));
    assert!(!fits(Value::bytes(b"ho".to_vec())) && !fits(Value::text("aGk=")));
    assert_eq!(of.empty().written(), "x\"6869\"");
    assert_eq!(schema(BYTES).empty().written(), "x\"\"");
}

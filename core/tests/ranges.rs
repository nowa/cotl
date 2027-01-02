//! The ranges of a schema, `minimum`, `maximum`, `minItems` and `maxItems`, and the
//! words of a pack that are not held (RFC 0017, "Packs").

use cotl_core::{
    Ahead, Entry, Facts, FailureCode, Fallible, Files, Host, Needs, Pack, Place, Record, Taker,
    UseError, Used, Value, load,
};

/// The place of a pack `p` with one action `p.do`, whose parameter `x` is this schema.
fn host(schema: &str) -> Host {
    let place = r#"{"place": "test", "level": 3, "packs": ["p"]}"#;
    let pack = format!(
        r#"{{"pack": "p", "actions": [{{"name": "p.do", "params":
            {{"type": "object", "properties": {{"x": {schema}}}, "required": ["x"]}}}}]}}"#
    );
    let pack = Pack::from_json(&pack).unwrap_or_else(|error| panic!("{schema}: {error}"));
    Host::new(Place::from_json(place).expect("the place"), vec![pack]).expect("the host")
}

/// What the reader says of a value that is written for the parameter.
fn read(schema: &str, written: &str) -> Option<String> {
    let text = format!("action a() {{\n  p.do x={written}\n}}\n");
    let found = cotl_core::check(&text, &host(schema));
    assert!(found.len() < 2, "{schema} {written}: {found:?}");
    found.first().map(|found| {
        assert_eq!(found.code.to_string(), "bad_arguments", "{written}");
        found.message.replace(" of `p.do`", "")
    })
}

/// What is said of the value where it is computed.
fn used(schema: &str, value: &Value) -> Option<String> {
    let host = host(schema);
    let params = host.params("p.do").expect("the action");
    params
        .property("x")
        .expect("the parameter")
        .refuses(value, Taker::Named("x"))
        .map(|misfit| misfit.message)
}

fn list(count: i64) -> Value {
    Value::list((0..count).map(Value::Int).collect())
}

/// A schema, a value as a file writes it, the same value computed, and what is said of
/// it, both where it is written and where it is computed: nothing where it is taken.
type Row = (&'static str, &'static str, Value, Option<&'static str>);

fn rows() -> Vec<Row> {
    let num = |number| Value::num(number).expect("a num");
    let time = |micros| Value::Duration(cotl_core::Duration(micros));
    let status = r#"{"type": "integer", "minimum": 1, "maximum": 255}"#;
    let part = r#"{"type": "number", "minimum": 0, "maximum": 1}"#;
    let third = r#"{"type": "number", "maximum": 0.3}"#;
    let least = r#"{"type": "number", "minimum": 0.5}"#;
    let minute = r#"{"type": "number", "minimum": 1, "maximum": 60}"#;
    let either = r#"{"type": ["integer", "string"], "minimum": 10}"#;
    let any = r#"{"maximum": 3}"#;
    let one = r#"{"type": "integer", "minimum": 7, "maximum": 7}"#;
    let great = r#"{"type": "number", "maximum": 9007199254740992.0}"#;
    let alternatives = r#"{"anyOf": [{"type": "integer"}, {"type": "null"}], "maximum": 5}"#;
    let command = r#"{"type": "array", "items": {"type": "integer"}, "minItems": 1}"#;
    let pair = r#"{"type": "array", "minItems": 2, "maxItems": 3}"#;
    let few = r#"{"type": "array", "maxItems": 1}"#;
    vec![
        (status, "1", Value::Int(1), None),
        (status, "255", Value::Int(255), None),
        (
            status,
            "0",
            Value::Int(0),
            Some("`x` is from 1 to 255, and this is 0"),
        ),
        (
            status,
            "300",
            Value::Int(300),
            Some("`x` is from 1 to 255, and this is 300"),
        ),
        (
            status,
            "-1",
            Value::Int(-1),
            Some("`x` is from 1 to 255, and this is -1"),
        ),
        (part, "0", Value::Int(0), None),
        (part, "1.0", num(1.0), None),
        (
            part,
            "1.5",
            num(1.5),
            Some("`x` is from 0 to 1, and this is 1.5"),
        ),
        (
            part,
            "-0.5",
            num(-0.5),
            Some("`x` is from 0 to 1, and this is -0.5"),
        ),
        // A duration is as many seconds: 300ms is not above 0.3, whose nearest number
        // of 64 bits is a little below it.
        (third, "300ms", time(300_000), None),
        (
            third,
            "301ms",
            time(301_000),
            Some("`x` is at most 0.3 seconds, and this is 301ms"),
        ),
        (minute, "1m", time(60_000_000), None),
        (
            minute,
            "2m",
            time(120_000_000),
            Some("`x` is from 1 to 60 seconds, and this is 2m"),
        ),
        (
            minute,
            "-2s",
            time(-2_000_000),
            Some("`x` is from 1 to 60 seconds, and this is -2s"),
        ),
        (
            least,
            "0",
            Value::Int(0),
            Some("`x` is 0.5 or more, and this is 0"),
        ),
        // A range says nothing of a value of another type.
        (either, "\"a\"", Value::text("a"), None),
        (either, "10", Value::Int(10), None),
        (
            either,
            "9",
            Value::Int(9),
            Some("`x` is 10 or more, and this is 9"),
        ),
        (any, "\"abcd\"", Value::text("abcd"), None),
        (any, "[1, 2, 3, 4]", list(4), None),
        (
            any,
            "4",
            Value::Int(4),
            Some("`x` is at most 3, and this is 4"),
        ),
        (one, "8", Value::Int(8), Some("`x` is 7, and this is 8")),
        // No number is rounded: the int above 2^53 is above the bound.
        (great, "9007199254740992", Value::Int(1 << 53), None),
        (
            great,
            "9007199254740993",
            Value::Int((1 << 53) + 1),
            Some("`x` is at most 9007199254740992, and this is 9007199254740993"),
        ),
        // A range beside alternatives is held, whichever a value is of.
        (alternatives, "none", Value::None, None),
        (alternatives, "5", Value::Int(5), None),
        (
            alternatives,
            "6",
            Value::Int(6),
            Some("`x` is at most 5, and this is 6"),
        ),
        (
            part,
            "2s",
            time(2_000_000),
            Some("`x` is from 0 to 1 seconds, and this is 2s"),
        ),
        (command, "[1]", list(1), None),
        (
            command,
            "[]",
            list(0),
            Some("`x` has 1 or more elements, and this has none"),
        ),
        (pair, "[1, 2]", list(2), None),
        (pair, "[1, 2, 3]", list(3), None),
        (
            pair,
            "[1]",
            list(1),
            Some("`x` has from 2 to 3 elements, and this has 1"),
        ),
        (
            pair,
            "[1, 2, 3, 4]",
            list(4),
            Some("`x` has from 2 to 3 elements, and this has 4"),
        ),
        (
            few,
            "[1, 2]",
            list(2),
            Some("`x` has at most 1 element, and this has 2"),
        ),
    ]
}

#[test]
fn a_value_outside_a_range_is_refused_where_it_is_written_and_where_it_is_computed() {
    for (schema, written, value, says) in rows() {
        let found = (read(schema, written), used(schema, &value));
        assert_eq!(found.0.as_deref(), says, "{schema} {written}");
        assert_eq!(found.1.as_deref(), says, "{schema} {written}");
    }
}

/// A message is no longer for a number that is: one that is written long is said by how
/// it begins, and one that decimal does not write in few digits as the language writes it.
#[test]
fn a_long_number_does_not_make_a_long_message() {
    let part = r#"{"type": "number", "minimum": 0, "maximum": 1}"#;
    let says = read(part, &format!("-0.{}", "1".repeat(400))).expect("it is below 0");
    let begins = "1".repeat(97);
    assert_eq!(
        says,
        format!("`x` is from 0 to 1, and this is -0.{begins}…")
    );
    let great = Value::num(1e150).expect("a num");
    assert_eq!(
        used(part, &great).as_deref(),
        Some("`x` is from 0 to 1, and this is num(\"1e+150\")")
    );
}

/// The kind of these values is known when the file is made ready, and what they are is
/// not: the range is held when the action is used.
#[test]
fn a_value_of_a_known_kind_is_held_when_the_action_is_used() {
    struct Nothing;
    impl Facts for Nothing {
        fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
            panic!("no fact is read, and `{name}` is asked for")
        }
    }
    impl Files for Nothing {
        fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
            Err(UseError::new(format!("no file `{path}`")))
        }
    }
    let host = host(r#"{"type": "number", "maximum": 5}"#);
    for (computed, given) in [
        ("n * 2", "40"),
        ("n / 2 + 0.5", "10.5"),
        ("len(range(n))", "20"),
    ] {
        let text = format!("action a(n: int) {{\n  p.do x={computed}\n}}\n");
        let loaded = load("a.cotl", &text, &host, &mut Nothing).expect("the file");
        let goes = |n: i64| {
            let mut args = Record::default();
            args.set("n".into(), Value::Int(n));
            let mut run = loaded.start("a", args).expect("the action");
            run.go(None, &mut Nothing, &Ahead(0))
        };
        assert!(matches!(goes(2), Needs::Call { .. }), "{computed}");
        match goes(20) {
            Needs::Failed(failure) => {
                assert_eq!(failure.code, FailureCode::BadArguments);
                let says = format!("`x` of `p.do` is at most 5, and this is {given}");
                assert_eq!(failure.message, says, "{computed}");
            }
            other => panic!("{computed} is more than the range has: {other:?}"),
        }
    }
}

#[test]
fn a_range_holds_an_element_and_a_field() {
    let statuses = r#"{"type": "array", "items": {"type": "integer", "minimum": 0}}"#;
    assert_eq!(
        read(statuses, "[0, -3]").as_deref(),
        Some("an element of `x` is 0 or more, and this is -3")
    );
    let size = r#"{"type": "object", "properties": {"width": {"type": "number", "maximum": 1}}}"#;
    assert_eq!(
        read(size, "{width: 5}").as_deref(),
        Some("`width` of `x` is at most 1, and this is 5")
    );
}

#[test]
fn a_written_number_is_one_of_the_values_of_a_schema_by_its_size() {
    let half = r#"{"enum": [0.5, 1, -1]}"#;
    for taken in ["0.5", "1", "1.0", "-1"] {
        assert_eq!(read(half, taken), None, "{taken}");
    }
    assert_eq!(
        read(half, "0.7").as_deref(),
        Some("`x` is 0.5, 1 or -1, and this is 0.7")
    );
    assert_eq!(
        read(half, "-2").as_deref(),
        Some("`x` is 0.5, 1 or -1, and this is -2")
    );
}

#[test]
fn a_range_without_a_value_or_without_a_number_is_no_pack() {
    let at = "actions[0].params.properties.x";
    for (schema, says) in [
        (
            r#"{"minimum": 5, "maximum": 1}"#,
            ": no value is in the range: `minimum` is 5, and `maximum` is 1",
        ),
        (
            r#"{"minItems": 2, "maxItems": 1}"#,
            ": no value is in the range: `minItems` is 2, and `maxItems` is 1",
        ),
        (
            r#"{"minItems": 0, "maxItems": -1}"#,
            ".maxItems: a whole number, 0 or more, was expected",
        ),
        (
            r#"{"minimum": "1"}"#,
            ".minimum: a number was expected, and this is a string",
        ),
        (
            r#"{"maximum": null}"#,
            ".maximum: a number was expected, and this is null",
        ),
        (
            r#"{"minItems": 1.5}"#,
            ".minItems: a whole number, 0 or more, was expected",
        ),
        (
            r#"{"maxItems": -1}"#,
            ".maxItems: a whole number, 0 or more, was expected",
        ),
    ] {
        let pack = format!(
            r#"{{"pack": "p", "actions": [{{"name": "p.do", "params":
                {{"type": "object", "properties": {{"x": {schema}}}}}}}]}}"#
        );
        let error = Pack::from_json(&pack).expect_err(schema).to_string();
        assert_eq!(error, format!("{at}{says}"), "{schema}");
    }
    // The two ends may be one, and no list has fewer elements than none.
    host(r#"{"minimum": 1, "maximum": 1.0}"#);
    assert_eq!(read(r#"{"type": "array", "minItems": 0}"#, "[]"), None);
}

#[test]
fn what_an_action_takes_is_told_with_its_range() {
    for (schema, told) in [
        (
            r#"{"type": "integer", "minimum": 1, "maximum": 255}"#,
            "an int from 1 to 255",
        ),
        (
            r#"{"type": "number", "maximum": 1}"#,
            "a number of at most 1",
        ),
        (
            r#"{"type": ["integer", "null"], "minimum": 0}"#,
            "an int of 0 or more or none",
        ),
        (
            r#"{"type": "array", "items": {"type": "string"}, "minItems": 1}"#,
            "a list of 1 or more texts",
        ),
        (
            r#"{"type": "array", "minItems": 2, "maxItems": 4}"#,
            "a list of 2 to 4 elements",
        ),
        (
            r#"{"type": "array", "items": {"type": "array", "items": {"type": "integer", "minimum": 1}, "maxItems": 3}}"#,
            "a list of lists of at most 3 ints of 1 or more",
        ),
        // What says nothing of the type is not told, and no list has less than nothing.
        (r#"{"type": "string", "minimum": 1}"#, "a text"),
        (
            r#"{"type": "array", "items": {"type": "string"}, "minItems": 0}"#,
            "a list of texts",
        ),
    ] {
        let lines = host(schema)
            .told(Entry::Action, "p.do")
            .expect("the action");
        assert!(
            lines.contains(&format!("    x: {told}")),
            "{schema}: {lines:?}"
        );
    }
}

/// The words of a pack that are not held, each as `PLACE WORD`.
fn not_held(pack: &str) -> Vec<String> {
    let pack = Pack::from_json(pack).unwrap_or_else(|error| panic!("{pack}: {error}"));
    let all = pack.not_held().into_iter();
    all.map(|word| format!("{} {}", word.at, word.word))
        .collect()
}

/// The words of a schema that are not held, without the place of the schema.
fn of_schema(schema: &str) -> Vec<String> {
    let pack = format!(r#"{{"pack": "p", "facts": [{{"name": "f", "type": {schema}}}]}}"#);
    let all = not_held(&pack).into_iter();
    all.map(|word| word.replacen("facts[0].type", "", 1).trim().to_owned())
        .collect()
}

#[test]
fn each_word_that_may_forbid_a_value_and_is_not_held_is_listed() {
    for (schema, says) in [
        // What is held, and what forbids nothing.
        (
            r#"{"type": "integer", "minimum": 0, "maximum": 5, "enum": [1], "description": "d",
                "title": "t", "default": 1, "examples": [1], "deprecated": true, "readOnly": true,
                "writeOnly": false, "$comment": "c", "$schema": "s", "$id": "i", "x-of-host": 1}"#,
            &[][..],
        ),
        (
            r#"{"type": "array", "items": {"type": "string", "pattern": "a"}, "minItems": 1,
                "maxItems": 2, "uniqueItems": true, "contains": {}}"#,
            &[".items pattern", "uniqueItems", "contains"],
        ),
        (
            r#"{"type": "integer", "exclusiveMinimum": 0, "multipleOf": 2, "maxium": 3}"#,
            &["exclusiveMinimum", "multipleOf", "maxium"],
        ),
        (
            r##"{"$ref": "#/a", "not": {"type": "null"}}"##,
            &["$ref", "not"],
        ),
        // The one format that the language knows is that of a time.
        (r#"{"type": "string", "format": "date-time"}"#, &[]),
        (r#"{"type": "string", "format": "uri"}"#, &[]),
        (r#"{"type": "string", "format": "email"}"#, &["format"]),
        // The members beside those that are named: all, none, or what is not held.
        (r#"{"type": "object", "additionalProperties": false}"#, &[]),
        (r#"{"type": "object", "additionalProperties": {}}"#, &[]),
        (
            r#"{"type": "object", "additionalProperties": {"type": "string"},
                "properties": {"minLength": {"type": "string", "minLength": 1}}}"#,
            &["additionalProperties", ".properties.minLength minLength"],
        ),
        // `const` is read where no `enum` stands beside it.
        (r#"{"const": 1}"#, &[]),
        (r#"{"enum": [1, 2], "const": 1}"#, &["const"]),
        // Of alternatives the types are read: those of `anyOf`, or else of `oneOf`, and
        // of neither beside a `type`.
        (
            r#"{"anyOf": [{"type": "integer", "minimum": 1, "title": "t", "x-a": 1},
                {"type": "object", "properties": {"a": {"pattern": "b"}}},
                {"oneOf": [{"type": "string", "enum": ["a"]}], "description": "d"}]}"#,
            &[
                ".anyOf[0] minimum",
                ".anyOf[1] properties",
                ".anyOf[2].oneOf[0] enum",
            ],
        ),
        (r#"{"oneOf": [{"type": "null"}], "maximum": 3}"#, &[]),
        (
            r#"{"type": "integer", "anyOf": [{"minimum": 1}], "oneOf": [{"maximum": 1}]}"#,
            &["anyOf", "oneOf"],
        ),
        (
            r#"{"oneOf": [{"type": "null"}], "anyOf": [{"type": "integer"}]}"#,
            &["oneOf"],
        ),
        (r#"{"items": true, "properties": {"a": false}}"#, &[]),
    ] {
        assert_eq!(of_schema(schema), says, "{schema}");
    }
}

#[test]
fn the_words_of_every_schema_of_a_pack_are_looked_at() {
    let pack = r#"{"pack": "p",
        "facts": [
          {"name": "a", "type": {"pattern": "1"}},
          {"name": "b", "params": {"type": "object", "properties": {
            "x": {"pattern": "2", "effect": ["reads"], "items": {"effect": ["reads"]}}}}}],
        "actions": [
          {"name": "c", "effect": ["writes"], "gives": false},
          {"name": "d", "params": {"type": "object", "minProperties": 1, "properties": {
            "x": {"type": "string", "effect": ["writes"], "minLength": 3}}},
           "gives": {"type": "object", "properties": {"y": {"pattern": "4", "effect": ["no"]}}}}],
        "events": [
          {"name": "e", "asked_for": {"type": "string", "pattern": "5"},
           "fields": {"type": "object", "properties": {"z": {"pattern": "6"}}},
           "answers": [{"name": "yes"}, {"name": "no", "params": {"type": "object",
             "properties": {"why": {"type": "string", "maxLength": 7, "effect": ["no"]}}}}]}]}"#;
    assert_eq!(
        not_held(pack),
        [
            "facts[0].type pattern",
            "facts[1].params.properties.x pattern",
            "facts[1].params.properties.x.items effect",
            "actions[1].params minProperties",
            "actions[1].params.properties.x minLength",
            "actions[1].gives.properties.y pattern",
            "actions[1].gives.properties.y effect",
            "events[0].asked_for pattern",
            "events[0].fields.properties.z pattern",
            "events[0].answers[1].params.properties.why maxLength",
            "events[0].answers[1].params.properties.why effect",
        ]
    );
}

/// The fields of a pack that are not read, each as `PLACE NEAR`.
fn not_read(pack: &str) -> Vec<String> {
    let pack = Pack::from_json(pack).unwrap_or_else(|error| panic!("{pack}: {error}"));
    let all = pack.not_read().into_iter();
    all.map(|field| {
        assert!(field.at.ends_with(&field.field), "{field:?}");
        format!("{} {}", field.at, field.near.unwrap_or("-"))
    })
    .collect()
}

#[test]
fn each_field_of_a_pack_that_is_not_read_is_listed_with_the_one_that_was_meant() {
    let pack = r#"{"pack": "p", "$schema": "s", "x-a": 1, "action": [], "owner": "o",
        "facts": [
          {"name": "a", "type": {"type": "string", "gives": 1}, "gives": {}, "streams": true},
          {"name": "b", "$comment": "c", "doc": "d", "main": "x"}],
        "actions": [
          {"name": "c", "type": {}, "of_runs": true, "stream": true, "effect": [], "waits": false}],
        "events": [
          {"name": "e", "answer": [], "params": {}, "witin": 1,
           "answers": [{"name": "yes", "x-b": 1, "param": {}, "description": "d"}]}]}"#;
    assert_eq!(
        not_read(pack),
        [
            "action actions",
            "owner -",
            "facts[0].gives type",
            "facts[0].streams stream",
            "facts[1].doc description",
            "facts[1].main -",
            "actions[0].type gives",
            "actions[0].of_runs of_run",
            "actions[0].stream -",
            "events[0].answer answers",
            "events[0].params fields",
            "events[0].witin within",
            "events[0].answers[0].param params",
            "events[0].answers[0].description -",
        ]
    );
}

#[test]
fn a_pack_with_every_field_that_is_read_has_none_that_is_not() {
    let pack = r#"{"pack": "p", "version": 1, "program": ["p"],
        "facts": [{"name": "a", "description": "d", "type": {}, "params": {"type": "object"},
          "effect": ["reads"], "stream": true, "of_run": true}],
        "actions": [{"name": "c", "description": "d", "params": {"type": "object",
          "properties": {"x": {}}}, "main": "x", "gives": {}, "effect": [], "of_run": true}],
        "events": [{"name": "e", "description": "d", "fields": {"type": "object"},
          "asked_for": {}, "combine": "first", "within": 1,
          "answers": [{"name": "yes", "main": "x", "params": {"type": "object",
            "properties": {"x": {}}}}]}]}"#;
    assert_eq!(not_read(pack), [""; 0]);
}

//! A host that takes what version 0.2.0 added, beside those of `host_0_1_0.rs` and
//! `host_0_1_1.rs`: it speaks JSON with the outside, in which bytes are a text in base64, and
//! its files declare records.
//!
//! **Nobody changes this file while versions begin with 0.2.** A version that does not build
//! it, or with which it says something else, is not compatible with 0.2.0: the version is to
//! be mended, or it is 0.3.0. What a later version adds has a host of its own. The same holds
//! from 0.2.0 on for the two beside it.

use std::sync::Arc;

use cotl_core::{
    Ahead, Bytes, Duration, Facts, FailureCode, Fallible, Files, Finding, Host, Kind, Kinds,
    Limits, Loaded, Needs, Pack, ParamType, Place, Record, Reply, Time, UnfitHead, UseError, Used,
    Value, load,
};
use cotl_rules::{Missed, Now, Occurrence, Output, Rules, Setup, Source};

const PACK: &str = r#"{"pack": "web", "version": 0,
  "facts": [{"name": "web.secret", "type": {"type": "string", "contentEncoding": "base64"}}],
  "actions": [{"name": "web.store", "main": "data", "effect": ["writes"],
    "params": {"type": "object", "required": ["data"], "properties": {
      "data": {"type": "string", "contentEncoding": "base64"},
      "at": {"type": "string", "format": "date-time"}}}}],
  "events": [
    {"name": "web.request", "within": 1, "fields": {"type": "object", "required": ["body", "seal"],
      "properties": {
        "body": {"type": "string", "contentEncoding": "base64"},
        "seal": {"type": "string"}}},
     "answers": [{"name": "reply", "main": "body", "params": {"type": "object", "required": ["body"],
       "properties": {"body": {"type": "string", "contentEncoding": "base64"}}}}]},
    {"name": "web.changed", "gathers": "paths", "fields": {"type": "object", "required": ["paths"],
      "properties": {"paths": {"type": "array", "items": {"type": "string"}}}}}]}"#;
const PLACE: &str =
    r#"{"place": "web", "level": 3, "packs": ["web"], "units": 100000, "calls": 100}"#;

const STEPS: &str = r#"
record item { name: text, size: int = 0, seal: bytes = none }

# Stores what the items hold.
action store(items: [item], head: bytes, ids: [int] = []) {
  web.store head + utf8.encode(join([i.name for i in items], ",")) as stored
  return {stored: stored, size: sum([i.size for i in items]), ids: ids}
}
"#;
const RULES: &str = r#"
on web.request when event.seal == hex.encode(hash.hmac_sha256(event.body, key=web.secret))
  => reply(event.body + x"21")
on web.request when event.seal == "?" => reply(slice(event.body, int(event.seal)))
on web.changed { web.store utf8.encode(join(event.paths, " ")) }
"#;

/// A host that keeps its secret and has no other file.
struct Web;

impl Facts for Web {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        assert_eq!(name, "web.secret");
        Ok(Value::bytes(*b"key"))
    }
}

impl Files for Web {
    fn used(&mut self, _: &str, _: &str) -> Result<Used, UseError> {
        Err(UseError::new("this host has no other files"))
    }
}

fn pack() -> Pack {
    let pack = Pack::from_json(PACK).expect("the pack");
    assert_eq!(pack.for_wire(), Ok(()));
    pack
}

fn host() -> Host {
    Host::new(Place::from_json(PLACE).expect("the place"), vec![pack()]).expect("the host")
}

fn steps(host: &Host) -> Result<Loaded, Vec<Finding>> {
    load("steps.cotl", STEPS, host, &mut Web)
}

/// The value of a text that came from outside.
fn read(text: &str) -> Value {
    Value::from_json(text, Limits::default()).expect("JSON")
}

fn json(value: &Value) -> String {
    value
        .to_json(&Ahead(0), Limits::default())
        .expect("no bytes are left in it")
}

#[test]
fn bytes_are_a_value_and_a_text_in_json() {
    let mut bytes = Bytes::new(*b"\x89PN");
    bytes.push(b"G");
    assert_eq!((bytes.len(), bytes.is_empty()), (4, false));
    assert_eq!(bytes.as_slice(), b"\x89PNG");
    let value = Value::Bytes(bytes);
    assert!(value.equals(&Value::bytes(*b"\x89PNG")));
    assert_eq!(value.kind(), Kind::Bytes);
    assert_eq!(Kind::ALL.len(), 10);
    assert!(value.to_json(&Ahead(0), Limits::default()).is_err());
    let marked = value.to_json_marked(&Ahead(0), Limits::default());
    assert_eq!(marked.expect("a text"), r#"{"$bytes": "iVBORw=="}"#);

    let host = host();
    let params = host.params("web.store").expect("the action");
    let given = params
        .read_wire(read(
            r#"{"data": "iVBORw==", "at": "2026-12-31T00:00:00Z"}"#,
        ))
        .expect("base64");
    let Value::Record(fields) = &given else {
        panic!("{given:?}")
    };
    assert!(
        fields
            .get_str("data")
            .is_some_and(|data| data.equals(&value))
    );
    assert!(matches!(fields.get_str("at"), Some(Value::Time(_))));
    assert!(json(&params.to_wire(&given)).contains(r#""data": "iVBORw==""#));
    let data = params.property("data").expect("the member");
    assert!(data.is_bytes());
    assert_eq!(data.kinds(), Kinds::BYTES);
    let refused = params.read_wire(read(r#"{"data": "no base64"}"#));
    assert_eq!(refused.expect_err("no bytes").code, FailureCode::BadInput);
}

#[test]
fn a_head_shows_the_records_and_the_lists_that_it_takes() {
    let host = host();
    let loaded = steps(&host).expect("a file without an error");
    let head = loaded.heads().next().expect("the action");
    let kinds: Vec<&ParamType> = head.params.iter().map(|param| &param.kind).collect();
    let of_items = ParamType::ListOf(Box::new(ParamType::Named("item".into())));
    let of_ints = ParamType::ListOf(Box::new(ParamType::Int));
    assert_eq!(kinds, [&of_items, &ParamType::Bytes, &of_ints]);
    let written: Vec<String> = kinds.iter().map(|kind| kind.written()).collect();
    assert_eq!(written, ["[item]", "bytes", "[int]"]);

    // A head that this host cannot begin is an error of the file, and not a warning.
    let host = host.with_head_rule(|heads| {
        let is_bare = |head: &&cotl_core::ActionHead| head.params.is_empty();
        assert_eq!(heads.iter().filter(is_bare).count(), 0);
        vec![UnfitHead::new(0, 0, "this host gives no list", "take one `item`").as_error()]
    });
    let found = steps(&host).expect_err("the head does not fit");
    assert_eq!(found[0].code.as_str(), "unfit_head");
}

#[test]
fn a_run_is_given_what_its_records_declare() {
    let host = host();
    let loaded = steps(&host).expect("a file without an error");
    let mut args = Record::default();
    let items = r#"[{"name": "a", "size": 3, "more": true}, {"name": "b"}]"#;
    args.set("items".into(), read(items));
    args.set("head".into(), Value::bytes(*b"> "));
    let mut run = loaded.start("store", args).expect("the action");
    let Needs::Call {
        id, action, args, ..
    } = run.go(None, &mut Web, &Ahead(0))
    else {
        panic!("it stores")
    };
    // The name is shared, and goes to a thread of the host without a copy.
    let action: Arc<str> = action;
    assert_eq!(&*action, "web.store");
    let data = args.get_str("data").expect("the main argument");
    assert!(data.equals(&Value::bytes(*b"> a,b")));
    let stored = Some((id, Reply::Gave(Value::Int(5))));
    let Needs::Done(gave) = run.go(stored, &mut Web, &Ahead(0)) else {
        panic!("it ends")
    };
    assert_eq!(json(&gave), r#"{"stored": 5, "size": 3, "ids": []}"#);

    // What does not fit fails before the first step, and says where.
    let mut args = Record::default();
    args.set("items".into(), read(r#"[{"name": "a"}, {"size": 1}]"#));
    args.set("head".into(), Value::bytes(Vec::new()));
    let mut run = loaded.start("store", args).expect("the action");
    let Needs::Failed(failure) = run.go(None, &mut Web, &Ahead(0)) else {
        panic!("a name is missing")
    };
    assert_eq!(failure.code, FailureCode::BadArguments);
    assert!(failure.message.contains("[1]"), "{}", failure.message);
}

fn now(seconds: i64) -> Now {
    Now {
        passed: Duration(seconds * Duration::SECOND),
        wall: Time::at((1_000_000 + seconds) * Duration::SECOND).expect("a moment"),
    }
}

/// An event that came as a line of JSON.
fn came(host: &Host, name: &str, fields: &str) -> Occurrence {
    let event = host.event_named(name).expect("the event");
    let fields = Record::from_json(fields, Limits::default()).expect("a record");
    let fields = event.read_wire(fields).expect("base64");
    Occurrence::new(name, fields)
}

/// What the rules say, as the host writes it.
fn says(host: &Host, rules: &mut Rules, at: Now) -> Vec<String> {
    let mut said = Vec::new();
    while let Some(output) = rules.next_output(&mut Web) {
        match output {
            Output::Call {
                number,
                action,
                args,
                ..
            } => {
                let params = host.packs()[0].params(&action).expect("the action");
                let args = params.to_wire(&Value::Record(args));
                said.push(format!("{action} {}", json(&args)));
                rules.call_ended(number, Ok(Value::None), at);
            }
            Output::Answer {
                name,
                number,
                answer,
                missed,
                ..
            } => {
                let event = host.event_named(&name).expect("the event");
                let answer = answer.map(|answer| event.answer_to_wire(&answer));
                let answer = answer.map_or_else(|| "none".to_owned(), |a| json(&Value::Record(a)));
                let Missed {
                    busy, failed, late, ..
                } = missed;
                said.push(format!("{name} {number}: {answer}, {busy}/{failed}/{late}"));
            }
            _ => {}
        }
    }
    said
}

#[test]
fn an_answer_says_whose_it_is_and_which_rules_missed_it() {
    let host = host();
    let gathers = |name| host.event_named(name).and_then(|event| event.gathers());
    assert_eq!(gathers("web.changed"), Some("paths"));
    assert_eq!(gathers("web.request"), None);
    let mut files = Web;
    let mut states = |_: &str| Ok(None);
    let setup = Setup::new(self::host(), Ahead(0), &mut files, &mut states);
    let (name, text) = ("rules.cotl", RULES);
    let mut rules =
        Rules::new(&[Source { name, text }], setup, now(0)).expect("a file without an error");
    let may_answer: Vec<bool> = rules.rules().iter().map(|r| r.head.may_answer).collect();
    assert_eq!(may_answer, [true, true, false]);

    // The HMAC of `hi` with the key `key`, one that no rule takes, and one with which a rule fails.
    let sealed = r#"{"body": "aGk=", "seal": "1c9dc82e5f8e5ed5a0180aad33b8204dea12fde2fb62ffb5e963035bf324a7a4"}"#;
    let bare = |seal| format!(r#"{{"body": "aGk=", "seal": "{seal}"}}"#);
    for fields in [sealed, &bare("other"), &bare("?")] {
        rules
            .event(came(&host, "web.request", fields).awaited(true), now(1))
            .expect("the event");
    }
    rules
        .event(
            came(&host, "web.changed", r#"{"paths": ["a", "b"]}"#),
            now(1),
        )
        .expect("the event");
    let said = says(&host, &mut rules, now(1));
    let expected = [
        r#"web.request 1: {"answer": "reply", "body": "aGkh"}, 0/0/0"#,
        "web.request 2: none, 0/0/0",
        "web.request 3: none, 0/1/0",
        r#"web.store {"data": "YSBi"}"#,
    ];
    assert_eq!(said, expected);
}

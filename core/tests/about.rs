//! What an error is about, and who gave a failure (RFC 0017, "What an error is about").

use cotl_core::{
    About, Ahead, By, Facts, Failure, FailureCode, Fallible, Files, Host, Kind, Needs, Pack, Place,
    Record, Reply, Step, UseError, Used, Value, Why, load,
};

/// A word that the data holds, and that no part may hold.
const SECRET: &str = "SECRET";

fn host() -> Host {
    let place = r#"{"place": "test", "level": 2, "packs": ["p"], "units": 5000, "calls": 3,
        "keeps": true, "limits": {"kept": 200, "depth": 20}}"#;
    let pack = r#"{"pack": "p",
      "actions": [{"name": "p.do", "params": {"type": "object", "properties": {
         "x": {},
         "width": {"type": "number", "minimum": 0.3, "maximum": 1},
         "wait": {"type": "number", "maximum": 60, "format": "duration"},
         "side": {"enum": ["left", "right", 3]},
         "words": {"type": "array", "items": {"type": "string"}, "minItems": 1, "maxItems": 2},
         "layout": {"type": "object", "properties": {
            "panes": {"type": "array", "items": {"type": "object",
               "properties": {"size": {"type": "integer", "minimum": 1}, "name": {"type": "string"}},
               "required": ["size"], "additionalProperties": false}}}}}}},
        {"name": "p.go", "params": {"type": "object", "properties": {
            "to": {"type": "string"}, "by": {"type": "string"}}, "required": ["to", "by"]}}],
      "facts": [{"name": "p.now"}, {"name": "p.of", "params": {"type": "object",
         "properties": {"id": {"type": "integer"}}, "required": ["id"]}}],
      "events": [{"name": "came", "fields": {"type": "object", "properties": {"from": {"type": "string"}}}}, {"name": "went", "fields": {"type": "object", "properties": {"to": {"type": "string"}}}}]}"#;
    let pack = Pack::from_json(pack).expect("the pack");
    Host::new(Place::from_json(place).expect("the place"), vec![pack]).expect("the host")
}

struct World;

/// Functions that stand one inside the other, more of them than the place takes.
fn deep() -> String {
    let each = (1..30).map(|at| format!("fn f{at}(n: int) = f{}(n) + 1\n", at + 1));
    each.chain(["fn f30(n: int) = n\n".to_owned()]).collect()
}

impl Facts for World {
    fn fact(&mut self, _: &str, _: &[Value]) -> Fallible<Value> {
        Err(Failure::new(FailureCode::Failed, SECRET))
    }
}

impl Files for World {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        match path {
            "lib.cotl" => Ok(Used {
                name: "lib.cotl".to_owned(),
                text: deep() + "action act(n: int) {}\nfn twice(n: int) = n * 2\n",
            }),
            _ => Err(UseError::new(format!("no file `{path}`"))),
        }
    }
}

/// The sentence says what the parts say: each name of theirs is in it, the kinds, and the
/// bounds.
fn agree(message: &str, about: &About) {
    let has = |part: &str| assert!(message.contains(part), "{part}: {message}");
    // A limit has the name that the place gives it, and the sentence says what it is.
    if !message.contains("deep inside one another") {
        about.name().inspect(|name| has(name));
    }
    about.within().inspect(|name| has(name));
    for step in about.path() {
        match step {
            Step::Field(name) => has(name),
            Step::Element => has("element"),
            other => panic!("{other:?}"),
        }
    }
    // What a text shows is said by what it does not show.
    if let Some(takes) = about.takes()
        && !message.contains("is not written as text")
    {
        has(&takes.to_string());
    }
    if let (Some(given), Some(Why::Kind) | None) = (about.given(), about.why()) {
        has(&given.to_string());
    }
    for missing in about.lacks() {
        has(missing);
    }
    // The values that a schema names are written out where the file is read alone.
    let mut values = about.one_of();
    if message.contains("one of the values that its schema names") {
        values.clear();
    }
    values.extend(about.least().into_iter().chain(about.most()));
    for value in values {
        match value {
            Value::Text(text) => has(text.as_str()),
            Value::Int(int) => has(&int.to_string()),
            Value::Num(num) => has(&num.get().to_string()),
            other => panic!("no schema writes {other:?} here"),
        }
    }
}

/// The code and the parts of the one finding of a file.
fn found(text: &str) -> String {
    let findings = match load("a.cotl", text, &host(), &mut World) {
        Ok(loaded) => loaded.warnings().to_vec(),
        Err(findings) => findings,
    };
    let [finding] = findings.as_slice() else {
        panic!("{text}: {findings:?}");
    };
    let about = finding.about.as_ref();
    about.inspect(|about| agree(&finding.message, about));
    let about = about.map_or("nothing".to_owned(), |about| about.to_json());
    format!("{} {about}", finding.code)
}

/// What is handed to the action `a` that is tried: each value has a secret in it.
fn data() -> Record {
    let mut inner = Record::default();
    inner.set(SECRET.into(), Value::text(SECRET));
    let mut data = Record::default();
    data.set("text".into(), Value::text(SECRET));
    data.set("record".into(), Value::Record(inner));
    data.set("list".into(), Value::list(vec![Value::text(SECRET); 3]));
    data.set("n".into(), Value::Int(77_123));
    data
}

/// The code of the failure of these steps, who gave it, and its parts.
fn fails(steps: &str) -> String {
    let text =
        format!("use \"lib.cotl\" as lib\nkeep kept = \"\"\naction a(d: record) {{\n{steps}\n}}\n");
    let host = host();
    let loaded = load("a.cotl", &text, &host, &mut World)
        .unwrap_or_else(|findings| panic!("{steps}: {findings:?}"));
    let mut args = Record::default();
    args.set("d".into(), Value::Record(data()));
    let mut run = loaded.start("a", args).expect("the action");
    let mut reply = None;
    loop {
        match run.go(reply.take(), &mut World, &Ahead(0)) {
            Needs::Failed(failure) => {
                let about = failure.about.as_ref();
                about.inspect(|about| agree(&failure.message, about));
                let about = about.map_or("nothing".to_owned(), |about| about.to_json());
                assert!(
                    !about.contains(SECRET) && !about.contains("77123"),
                    "{about}"
                );
                return format!("{} {} {about}", failure.code.as_str(), failure.by);
            }
            Needs::Call { id, .. } => reply = Some((id, Reply::Gave(Value::None))),
            other => panic!("{steps}: {other:?}"),
        }
    }
}

#[test]
fn a_finding_has_the_parts_of_its_sentence() {
    for (text, says) in [
        (
            "action a() { p.do width=5 }",
            r#"bad_arguments {"why": "range", "name": "width", "in": "p.do", "given": ["int"], "least": 0.3, "most": 1}"#,
        ),
        (
            "action a() { p.do width=\"5\" }",
            r#"bad_arguments {"why": "kind", "name": "width", "in": "p.do", "takes": ["int", "num"], "given": ["text"]}"#,
        ),
        (
            "action a() { p.do wait=2m }",
            r#"bad_arguments {"why": "range", "name": "wait", "in": "p.do", "given": ["duration"], "most": 60}"#,
        ),
        (
            "action a() { p.do side=\"up\" }",
            r#"bad_arguments {"why": "one_of", "name": "side", "in": "p.do", "one_of": ["left", "right", 3]}"#,
        ),
        (
            "action a() { p.do words=[] }",
            r#"bad_arguments {"why": "count", "name": "words", "in": "p.do", "least": 1, "most": 2}"#,
        ),
        (
            "action a() { p.do words=[\"a\", 1] }",
            r#"bad_arguments {"why": "kind", "name": "words", "in": "p.do", "path": ["[]"], "takes": ["text"], "given": ["int"]}"#,
        ),
        (
            "action a() { p.do layout={panes: [{size: 0}]} }",
            r#"bad_arguments {"why": "range", "name": "layout", "in": "p.do", "path": ["panes", "[]", "size"], "given": ["int"], "least": 1}"#,
        ),
        (
            "action a() { p.do layout={panes: [{name: \"n\"}]} }",
            r#"bad_arguments {"why": "missing", "name": "layout", "in": "p.do", "path": ["panes", "[]", "size"]}"#,
        ),
        (
            "action a() { p.do layout={panes: [{size: 1, big: 2}]} }",
            r#"bad_arguments {"why": "unknown", "name": "layout", "in": "p.do", "path": ["panes", "[]", "big"]}"#,
        ),
        (
            "action a() { p.do height=1 }",
            r#"bad_arguments {"why": "unknown", "name": "height", "in": "p.do"}"#,
        ),
        (
            "action a() { p.do width=1 width=1 }",
            r#"bad_arguments {"why": "twice", "name": "width", "in": "p.do"}"#,
        ),
        (
            "action a() { p.go }",
            r#"bad_arguments {"why": "missing", "name": "to", "in": "p.go"}"#,
        ),
        (
            "action a() { p.go to=\"x\" }",
            r#"bad_arguments {"why": "missing", "name": "by", "in": "p.go"}"#,
        ),
        (
            "action a() { let x = p.of(\"a\") }",
            r#"bad_arguments {"why": "kind", "name": "id", "in": "p.of", "takes": ["int"], "given": ["text"]}"#,
        ),
        (
            "action a() { let x = p.of() }",
            r#"bad_arguments {"why": "missing", "name": "id", "in": "p.of"}"#,
        ),
        (
            "fn f(n: int) = n\naction a() { let x = f(\"a\") }",
            r#"bad_arguments {"why": "kind", "name": "n", "in": "f", "takes": ["int"], "given": ["text"]}"#,
        ),
        (
            "fn f(n: int) = n\naction a() { let x = f() }",
            r#"bad_arguments {"why": "missing", "name": "n", "in": "f"}"#,
        ),
        (
            "action b(n: int) {}\naction a() { b n=\"a\" }",
            r#"bad_arguments {"why": "kind", "name": "n", "in": "b", "takes": ["int"], "given": ["text"]}"#,
        ),
        (
            "action a() { let x = len(3) }",
            r#"bad_arguments {"why": "kind", "name": "x", "in": "len", "takes": ["text", "bytes", "list", "record"], "given": ["int"]}"#,
        ),
        ("action a() { let x = 1 + \"a\" }", "bad_kind nothing"),
        (
            "action a() { let x = -\"a\" }",
            r#"bad_kind {"takes": ["int", "num", "duration"], "given": ["text"]}"#,
        ),
        (
            "let t = f\"{[1]}\"",
            r#"bad_kind {"takes": ["bool", "int", "num", "duration", "time", "text"], "given": ["list"]}"#,
        ),
        (
            "action a() { let x = p.then }",
            r#"no_fact {"name": "p.then"}"#,
        ),
        (
            "action a() { p.do x=failed.message }",
            r#"no_fact {"name": "failed"}"#,
        ),
        ("action a() { p.don }", r#"no_action {"name": "p.don"}"#),
        (
            "action a() { let x = lenn([]) }",
            r#"no_function {"name": "lenn"}"#,
        ),
        ("on cane { p.do }", r#"no_event {"name": "cane"}"#),
        (
            "on came { p.do x=event.form }",
            r#"event_field {"name": "form", "in": "came"}"#,
        ),
        (
            "on came, went { p.do x=event.form }",
            r#"event_field {"name": "form"}"#,
        ),
        (
            "use \"lib.cotl\" as lib\naction a() { lib.none }",
            r#"no_action {"name": "none", "in": "lib"}"#,
        ),
        (
            "use \"lib.cotl\" as lib\naction a() { let x = lib.none(1) }",
            r#"no_function {"name": "none", "in": "lib"}"#,
        ),
        (
            "use \"lib.cotl\" as lib\naction a() { lib.act n=\"a\" }",
            r#"bad_arguments {"why": "kind", "name": "n", "in": "lib.act", "takes": ["int"], "given": ["text"]}"#,
        ),
        ("action a() { let x = ; }", "syntax nothing"),
    ] {
        assert_eq!(found(text), says, "{text}");
    }
}

#[test]
fn a_failure_has_the_parts_of_its_sentence_and_nothing_of_the_data() {
    for (steps, says) in [
        (
            "p.do width=d.n",
            r#"bad_arguments language {"why": "range", "name": "width", "in": "p.do", "given": ["int"], "least": 0.3, "most": 1}"#,
        ),
        (
            "p.do width=d.text",
            r#"bad_arguments language {"why": "kind", "name": "width", "in": "p.do", "takes": ["int", "num"], "given": ["text"]}"#,
        ),
        (
            "p.do wait=1h * d.n",
            r#"bad_arguments language {"why": "range", "name": "wait", "in": "p.do", "given": ["duration"], "most": 60}"#,
        ),
        (
            "p.do side=d.text",
            r#"bad_arguments language {"why": "one_of", "name": "side", "in": "p.do", "one_of": ["left", "right", 3]}"#,
        ),
        (
            "p.do words=d.list",
            r#"bad_arguments language {"why": "count", "name": "words", "in": "p.do", "least": 1, "most": 2}"#,
        ),
        (
            "p.do words=[d.n]",
            r#"bad_arguments language {"why": "kind", "name": "words", "in": "p.do", "path": ["[]"], "takes": ["text"], "given": ["int"]}"#,
        ),
        (
            "p.do layout={panes: [{size: 1}, {size: 1 - d.n}]}",
            r#"bad_arguments language {"why": "range", "name": "layout", "in": "p.do", "path": ["panes", "[]", "size"], "given": ["int"], "least": 1}"#,
        ),
        (
            "p.do layout={panes: [d.record]}",
            r#"bad_arguments language {"why": "unknown", "name": "layout", "in": "p.do", "path": ["panes", "[]"]}"#,
        ),
        (
            "p.do layout={panes: [{size: 1, (d.text): 2}]}",
            r#"bad_arguments language {"why": "unknown", "name": "layout", "in": "p.do", "path": ["panes", "[]"]}"#,
        ),
        (
            "p.do x=d.record.SECRET.SECRET",
            "wrong_kind language nothing",
        ),
        ("let x = p.of(d.text)", "failed host nothing"),
        ("let x = p.now", "failed host nothing"),
        (
            "let x = lib.twice(d.text)",
            r#"bad_arguments language {"why": "kind", "name": "n", "in": "twice", "takes": ["int"], "given": ["text"]}"#,
        ),
        (
            "lib.act n=d.text",
            r#"bad_arguments language {"why": "kind", "name": "n", "in": "act", "takes": ["int"], "given": ["text"]}"#,
        ),
        (
            "let x = len(d.n)",
            r#"wrong_kind language {"name": "x", "in": "len", "takes": ["text", "bytes", "list", "record"], "given": ["int"]}"#,
        ),
        (
            "let x = split(d.text, d.n)",
            r#"wrong_kind language {"name": "sep", "in": "split", "takes": ["text"], "given": ["int"]}"#,
        ),
        ("let x = d.n + d.text", "wrong_kind language nothing"),
        (
            "let x = -d.text",
            r#"wrong_kind language {"takes": ["int", "num", "duration"], "given": ["text"]}"#,
        ),
        (
            "for x in d.n { p.do }",
            r#"wrong_kind language {"takes": ["list"], "given": ["int"]}"#,
        ),
        (
            "let x = d.record.host",
            r#"not_there language {"name": "host"}"#,
        ),
        (
            "let x = d.record[d.text + \"S\"]",
            "not_there language nothing",
        ),
        ("let x = d.list[9]", "not_there language nothing"),
        (
            "let x = f\"{d.list}\"",
            r#"wrong_kind language {"takes": ["bool", "int", "num", "duration", "time", "text"], "given": ["list"]}"#,
        ),
        ("let x = int(d.text)", "bad_input language nothing"),
        (
            "fail {code: \"mine\", message: d.text}",
            "mine script nothing",
        ),
        ("fail d.text", "failed script nothing"),
        (
            "p.do x=-d.text else { fail failed }",
            "wrong_kind script nothing",
        ),
        (
            "for x in range(9000) { let y = x }",
            r#"limit language {"name": "units", "most": 5000}"#,
        ),
        (
            "p.do\np.do\np.do\np.do",
            r#"limit language {"name": "calls", "most": 3}"#,
        ),
        (
            "let x = lib.f1(1)",
            r#"limit language {"name": "depth", "most": 20}"#,
        ),
        (
            "set kept = join([d.text for x in range(40)], \"\")",
            r#"limit language {"name": "kept", "most": 200}"#,
        ),
    ] {
        assert_eq!(fails(steps), says, "{steps}");
    }
}

/// A host reads the parts by their names, and needs no reader of JSON for them.
/// What has no part in a `match` stands as a part begins with it, where that is known.
#[test]
fn a_match_says_what_has_no_part() {
    let records = "record a { kind: \"a\" }\nrecord b { kind: \"b\" }\nrecord c { kind: \"c\" }\nrecord every = a | b | c\n";
    for (text, says) in [
        (
            "fn f(x: every) = match x { b => 1 }",
            r#"missing_case {"lacks": ["a", "c"]}"#,
        ),
        (
            "action f(x: every) { match x { b pass; c { stop } } }",
            r#"missing_case {"lacks": ["a"]}"#,
        ),
        (
            "fn f(x: \"on\" | \"off\" = none) = match x { \"on\" => 1 }",
            r#"missing_case {"lacks": ["\"off\"", "none"]}"#,
        ),
        (
            "fn f(x: bool) = match x { true => 1 }",
            r#"missing_case {"lacks": ["false"]}"#,
        ),
        ("fn f(x: int) = match x { 1 => 1 }", "missing_case nothing"),
    ] {
        assert_eq!(found(&format!("{records}{text}\n")), says, "{text}");
    }
}

#[test]
fn the_parts_are_given_by_their_names() {
    let text = "action a() { p.do layout={panes: [{size: 0}]} side=3 }";
    let findings = load("a.cotl", text, &host(), &mut World).expect_err("a finding");
    let about = findings[0].about.as_ref().expect("the parts");
    assert_eq!(about.why(), Some(Why::Range));
    assert_eq!(
        (about.name(), about.within()),
        (Some("layout"), Some("p.do"))
    );
    let step = |name: &str| Step::Field(name.to_owned());
    assert_eq!(about.path(), [step("panes"), Step::Element, step("size")]);
    let given = about.given().expect("the kind");
    assert_eq!(given.kinds().collect::<Vec<_>>(), [Kind::Int]);
    assert!(about.takes().is_none() && about.one_of().is_empty() && about.most().is_none());
    assert!(matches!(about.least(), Some(Value::Int(1))));
    // The same as a value, for a host that hands it on as one.
    let Value::Record(record) = about.to_value() else {
        panic!("the parts are a record");
    };
    assert!(matches!(record.get_str("in"), Some(Value::Text(name)) if name.as_str() == "p.do"));
    assert!(record.get_str("takes").is_none());
}

/// Each word is one of its own, and what a host prints is what the enum says.
#[test]
fn each_word_is_one_of_its_own() {
    let words = |words: Vec<String>| {
        let every = words.len();
        let set: std::collections::BTreeSet<_> = words.into_iter().collect();
        assert_eq!(set.len(), every);
    };
    words(Why::ALL.iter().map(Why::to_string).collect());
    words(By::ALL.iter().map(By::to_string).collect());
    assert_eq!(By::default(), By::Host);
}

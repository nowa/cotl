//! Facts whose value depends on the file that the use is written in (RFC 0017, "Packs"):
//! whose name the host is handed, and what a pack may say.

use cotl_core::tools::Noting;
use cotl_core::{
    Ahead, Facts, Fallible, Files, Host, Loaded, Needs, Pack, Place, Record, UseError, Used, Value,
    load,
};

const DESK: &str = r#"{
  "pack": "desk",
  "version": 1,
  "facts": [
    {"name": "here", "type": {"type": "string"}, "of_file": true},
    {"name": "branch", "type": {"type": "string"}}
  ],
  "actions": [
    {"name": "note", "main": "text",
     "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}
  ]
}"#;

const LIB: &str = "\
let at = here
fn said(x) = f\"{x} of {here}\"
action tells(x: int) { note said(x) }
";

struct Lib;

impl Files for Lib {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Ok(Used {
            name: path.to_owned(),
            text: LIB.to_owned(),
        })
    }
}

fn host() -> Host {
    let place = r#"{"place": "p", "level": 3, "packs": ["desk"]}"#;
    let packs = vec![Pack::from_json(DESK).expect("the pack")];
    Host::new(Place::from_json(place).expect("the place"), packs).expect("the host")
}

fn loaded(source: &str) -> Loaded {
    load("main.cotl", source, &host(), &mut Lib).unwrap_or_else(|found| panic!("{found:#?}"))
}

/// A host that says the name of the file.
struct Named;

impl Facts for Named {
    fn fact(&mut self, name: &str, args: &[Value]) -> Fallible<Value> {
        assert!(args.is_empty());
        assert_ne!(name, "here", "it is asked for with its file");
        Ok(Value::text(name))
    }

    fn fact_of_file(&mut self, file: &str, name: &str) -> Fallible<Value> {
        assert_eq!(name, "here");
        Ok(Value::text(file))
    }
}

/// A host of before, which knows nothing of such facts.
struct Plain;

impl Facts for Plain {
    fn fact(&mut self, name: &str, args: &[Value]) -> Fallible<Value> {
        assert!(args.is_empty());
        Ok(Value::text(name))
    }
}

const MAIN: &str = "\
use \"lib.cotl\" as lib
fn own(x) = f\"{x} of {here}\"
let all = [here, lib.at, lib.said(1), own(1), branch, [here for x in range(2)], any x in [1] where here == \"main.cotl\"]
action main() {
  note here
  lib.tells 1
  lib.tells x each x in [2]
  note lib.said(branch)
}
";

/// What `all` is, by the engine and by what it is held against.
fn all(facts: &mut dyn Facts) -> String {
    let computed = loaded(MAIN).compute_checked("all", facts, &Ahead(0));
    let value = computed.expect("the `let`").value.expect("a value");
    value.written()
}

#[test]
fn the_host_is_handed_the_file_in_which_the_use_is_written() {
    assert_eq!(
        all(&mut Named),
        r#"["main.cotl", "lib.cotl", "1 of lib.cotl", "1 of main.cotl", "branch", ["main.cotl", "main.cotl"], true]"#
    );
}

#[test]
fn a_host_that_does_not_know_of_them_gives_each_file_the_same() {
    assert_eq!(
        all(&mut Plain),
        r#"["here", "here", "1 of here", "1 of here", "branch", ["here", "here"], false]"#
    );
}

/// The steps of an action are those of the file that it stands in, whoever uses it.
#[test]
fn a_step_asks_with_the_file_that_it_stands_in() {
    for checked in [false, true] {
        let of = loaded(MAIN);
        let run = if checked {
            of.start_checked("main", Record::default())
        } else {
            of.start("main", Record::default())
        };
        let (mut run, mut noted, mut answer) = (run.expect("the action"), Vec::new(), None);
        loop {
            match run.go(answer.take(), &mut Named, &Ahead(0)) {
                Needs::Call { id, args, .. } => {
                    noted.push(args.get_str("text").expect("a text").written());
                    answer = Some((id, cotl_core::Reply::Gave(Value::None)));
                }
                Needs::Done(_) => break,
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(
            noted,
            [
                r#""main.cotl""#,
                r#""1 of lib.cotl""#,
                r#""2 of lib.cotl""#,
                r#""branch of lib.cotl""#
            ]
        );
    }
}

#[test]
fn a_pack_says_it_of_a_fact_without_arguments_alone() {
    let pack = |more: &str| {
        let text = format!(r#"{{"pack": "p", "version": 0, "facts": [{{"name": "here"{more}}}]}}"#);
        Pack::from_json(&text).map_err(|error| error.to_string())
    };
    let params = r#", "params": {"type": "object", "properties": {"x": {"type": "string"}}}"#;
    for (more, why) in [
        (params, "`of_file` is for a fact without `params`"),
        (
            r#", "stream": true"#,
            "`of_file` is for a fact that is no stream",
        ),
    ] {
        assert!(pack(more).is_ok(), "{more}");
        assert!(
            pack(&format!(r#"{more}, "of_file": false"#)).is_ok(),
            "{more}"
        );
        let refused = pack(&format!(r#"{more}, "of_file": true"#)).expect_err(more);
        assert!(refused.contains(why), "{refused}");
    }
    let refused = pack(r#", "of_file": 1"#).expect_err("a number");
    assert!(refused.contains("of_file"), "{refused}");
    // It is read, so it is none of what the tool tells that a pack has for nothing.
    assert!(Pack::from_json(DESK).unwrap().not_read().is_empty());
}

/// Two hosts where it differs are not the same, and a list of names says it.
#[test]
fn it_is_told_of_the_fact() {
    let other = DESK.replace(", \"of_file\": true", "");
    let place = || Place::from_json(r#"{"place": "p", "level": 3, "packs": ["desk"]}"#).unwrap();
    let other = Host::new(place(), vec![Pack::from_json(&other).unwrap()]).unwrap();
    assert_ne!(host().described(), other.described());
    let said = host().described().join("\n");
    assert!(
        said.contains("of the file that the use is written in"),
        "{said}"
    );
    let json = host().described_json().join("\n");
    assert!(json.contains(r#""of_file": true"#), "{json}");
}

/// What was read is listed with its file, where that is not the one that is looked at.
#[test]
fn what_was_read_names_the_other_file() {
    let of = loaded(MAIN);
    let mut facts = Named;
    let mut noting = Noting::new(&of, &mut facts);
    let value = of.compute_checked("all", &mut noting, &Ahead(0));
    assert!(value.expect("the `let`").value.is_ok());
    let (read, more) = noting.read(&Ahead(0));
    let read: Vec<String> = (read
        .iter()
        .map(|(said, value)| format!("{said} is {}", value.written())))
    .collect();
    assert_eq!(
        read,
        [
            r#"here is "main.cotl""#,
            r#"here of lib.cotl is "lib.cotl""#,
            r#"branch is "branch""#
        ]
    );
    assert_eq!(more, 0);
}

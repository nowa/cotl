//! What an action of a pack is given is held to its schema, though a run looks only at the
//! arguments that are not known to fit from the file alone. That is worked out when a step is
//! used once more, and holds for all of its uses from then on, in every run of the file. The
//! reference looks at each argument at every use, and a run is done by the engine with the
//! reference beside it: where the one gives an argument on that the other refuses, the test
//! fails.

use cotl_core::{
    Ahead, Facts, Fallible, Files, Host, Loaded, Needs, Pack, Place, Record, Reply, UseError, Used,
    Value, load,
};

const DESK: &str = r#"{"pack": "desk",
  "facts": [{"name": "ticks", "type": {"type": "integer"}},
            {"name": "word", "type": {"type": "string"}}],
  "actions": [{"name": "take", "gives": {}, "params": {"type": "object", "properties": {
    "i": {"type": "integer"}, "n": {"type": "number"}, "t": {"type": "string"},
    "b": {"type": "boolean"}, "few": {"type": "integer", "minimum": 1, "maximum": 5},
    "one": {"enum": ["a", "1"]}, "xs": {"type": "array", "items": {"type": "integer"}},
    "r": {"type": "object", "properties": {"i": {"type": "integer"}, "w": {}}, "required": ["i"]}
  }}}]}"#;

struct NoFiles;

impl Files for NoFiles {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Err(format!("no file `{path}`").into())
    }
}

/// A host whose facts are not what its pack says of them.
struct Wrong;

impl Facts for Wrong {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        Ok(match name {
            "ticks" => Value::text("three"),
            _ => Value::Int(3),
        })
    }
}

/// What a run of these steps gave its host, use after use, and how it ended. The file is run
/// three times, each time with the same end.
fn ran(steps: &str) -> String {
    let source =
        format!("action main(a: int, written) {{ let s = json.parse(written)\n{steps}\n}}\n");
    let place = r#"{"place": "run", "level": 3, "packs": ["desk"], "parallel": 2}"#;
    let packs = vec![Pack::from_json(DESK).expect("the pack")];
    let host = Host::new(Place::from_json(place).expect("the place"), packs).expect("the host");
    let loaded = load("given.cotl", &source, &host, &mut NoFiles)
        .unwrap_or_else(|findings| panic!("{source}\n{findings:#?}"));
    let first = ran_once(&loaded);
    for _ in 0..2 {
        assert_eq!(ran_once(&loaded), first, "{source}");
    }
    first
}

fn ran_once(loaded: &Loaded) -> String {
    let mut args = Record::default();
    args.set("a".into(), Value::Int(7));
    args.set("written".into(), Value::text("\"a\""));
    let mut run = loaded.start_checked("main", args).expect("`main`");
    let (mut said, mut open) = (String::new(), Vec::new());
    let mut needs = run.go(None, &mut Wrong, &Ahead(0));
    loop {
        let answer = match needs {
            Needs::Call { id, args, at, .. } => {
                let mut shown = String::new();
                cotl_core::tools::ops::write(&Value::Record(args), &mut shown);
                said += &format!("{}: {shown}\n", at.line);
                open.push(id);
                None
            }
            Needs::Answers => Some((open.remove(0), Reply::Gave(Value::None))),
            Needs::Done(_) => return said + "done",
            Needs::Failed(failure) => {
                let line = failure.at.as_ref().map_or(0, |at| at.line);
                return format!("{said}{line}: {failure}");
            }
            other => panic!("the run needs {other:?}"),
        };
        needs = run.go(answer, &mut Wrong, &Ahead(0));
    }
}

#[test]
fn what_is_not_known_to_fit_is_looked_at() {
    for (steps, expected) in [
        // Each of these is known to fit.
        (
            "take i=a\n  take n=a / 2 b=a > 1\ntake t=f\"{a}\" xs=[a, a + 1]\ntake r={i: a, w: s}",
            "2: {i: 7}\n3: {n: 3.5, b: true}\n4: {t: \"7\", xs: [7, 8]}\n5: {r: {i: 7, w: \"a\"}}\ndone",
        ),
        // The range, and the values of an `enum`.
        (
            "take few=a - 3\ntake few=a",
            "2: {few: 4}\n3: bad_arguments: ",
        ),
        (
            "take one=f\"{a - 6}\"\ntake one=f\"{a}\"",
            "2: {one: \"1\"}\n3: bad_arguments: ",
        ),
        // What a pack says of a fact need not be so, at whatever depth it stands.
        ("take i=ticks", "2: bad_arguments: "),
        ("\ntake t=word", "3: bad_arguments: "),
        ("take xs=[a, ticks]", "2: bad_arguments: "),
        ("take r={i: ticks}", "2: bad_arguments: "),
        ("take b=a > 1 i=ticks", "2: bad_arguments: "),
        ("let x = ticks\ntake i=x", "3: bad_arguments: "),
        // A value that may be of any kind.
        ("take t=s\ntake i=s", "2: {t: \"a\"}\n3: bad_arguments: "),
        ("take i=if s == 1 then a else s", "2: bad_arguments: "),
        // A use for each element, one after another and beside one another.
        (
            "for x in [a, s] { take i=x }",
            "2: {i: 7}\n2: bad_arguments: ",
        ),
        ("take i=x each x in [a, s]", "2: {i: 7}\n2: bad_arguments: "),
        (
            "take i=x each x in [a, a, s] concurrent 2",
            "2: {i: 7}\n2: {i: 7}\n2: bad_arguments: ",
        ),
        (
            "take i=a + 1 each x in [s, s] concurrent 2",
            "2: {i: 8}\n2: {i: 8}\ndone",
        ),
        // An `else` has its turn, and a use that is tried again is not given anything else.
        (
            "take few=a else { take i=a }\ntake i=s else pass",
            "2: {i: 7}\ndone",
        ),
        ("take few=a retry 2", "2: bad_arguments: "),
    ] {
        let found = ran(steps);
        let fits = match expected.strip_suffix("bad_arguments: ") {
            Some(_) => found.starts_with(expected),
            None => found == expected,
        };
        assert!(fits, "{steps}\n{found}");
    }
}

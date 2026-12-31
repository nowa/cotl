//! What a run counts does not turn on what its host does with the values that go
//! between the two (RFC 0017, "The language: limits"): one host lets go at once of all
//! that it was asked with and of all that it gives, and another holds all of it to the
//! end. A run counts the same with both, in the engine alone and with the reference
//! beside it.

use cotl_core::{
    Ahead, Facts, Failure, FailureCode, Fallible, Files, Host, Loaded, Needs, Pack, Place, Record,
    Reply, Run, UseError, Used, Value, Waiting, load,
};

const DESK: &str = r#"{
  "pack": "desk",
  "version": 1,
  "facts": [
    {"name": "words"},
    {"name": "long"},
    {"name": "table"},
    {"name": "ready"},
    {"name": "size", "params": {"type": "object", "properties": {"x": {}}, "required": ["x"]}},
    {"name": "same", "params": {"type": "object", "properties": {"x": {}}, "required": ["x"]}},
    {"name": "rows", "stream": true,
     "params": {"type": "object", "properties": {"x": {}}, "required": ["x"]}}
  ],
  "actions": [
    {"name": "echo", "main": "x", "params": {"type": "object", "properties": {"x": {}}}},
    {"name": "once", "main": "x", "params": {"type": "object", "properties": {"x": {}}}},
    {"name": "takes", "main": "x", "params": {"type": "object", "properties": {"x": {}}}},
    {"name": "fails", "main": "x", "params": {"type": "object", "properties": {"x": {}}}}
  ]
}"#;

struct NoFiles;

impl Files for NoFiles {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Err(format!("no file `{path}`").into())
    }
}

fn numbers() -> Value {
    Value::list((0..100).map(Value::Int).collect())
}

/// A host that holds everything that goes between it and a run, or nothing.
#[derive(Default)]
struct Desk {
    holds: bool,
    held: Vec<Value>,
    kept: Option<Value>,
    /// How often `ready` was asked, and whether `once` was used.
    asked_ready: u32,
    used_once: bool,
    /// How many elements were taken from the stream that is open, and what it gives.
    open: (u32, Value),
}

impl Desk {
    fn new(holds: bool) -> Self {
        Self {
            holds,
            ..Self::default()
        }
    }

    /// Holds a value, where this host does.
    fn hold(&mut self, value: &Value) {
        if self.holds {
            self.held.push(value.clone());
        }
    }

    fn answer(&mut self, action: &str, args: &Record) -> Reply {
        // Without a value of the run, what comes back is of the host alone.
        let x = match args.get_str("x") {
            None | Some(Value::None) => numbers(),
            Some(x) => x.clone(),
        };
        self.hold(&x);
        match action {
            "echo" => return Reply::Gave(x),
            "once" if self.used_once => return Reply::Gave(Value::None),
            "once" => self.used_once = true,
            "takes" => return Reply::Gave(Value::None),
            _ => {}
        }
        let mut failure = Failure::new(FailureCode::named("broken"), "it broke");
        failure.result = x;
        Reply::Failed(failure)
    }
}

impl Facts for Desk {
    fn fact(&mut self, name: &str, args: &[Value]) -> Fallible<Value> {
        args.iter().for_each(|value| self.hold(value));
        let given = match name {
            "words" => numbers(),
            "long" => Value::text("a b ".repeat(1600)),
            "same" => args[0].clone(),
            "size" => Value::Int(1),
            "ready" => {
                self.asked_ready += 1;
                Value::bool(self.asked_ready > 1)
            }
            _ => {
                let mut table = Record::default();
                table.set("rows".into(), Value::list(vec![numbers(), numbers()]));
                table.set("n".into(), Value::Int(1));
                table.set(
                    "name ".repeat(80).as_str().into(),
                    Value::text("x".repeat(640)),
                );
                Value::Record(table)
            }
        };
        self.hold(&given);
        Ok(given)
    }

    fn kept(&mut self, _: &str, _: &str) -> Option<Value> {
        // A host that lets go reads what it keeps anew, as from a file.
        let kept = self.kept.as_ref()?;
        Some(match self.holds {
            true => kept.clone(),
            false => written_anew(kept),
        })
    }

    fn keep(&mut self, _: &str, _: &str, value: Value, _: u64) -> Fallible<()> {
        self.kept = Some(match self.holds {
            true => value,
            false => written_anew(&value),
        });
        Ok(())
    }
}

/// A value as a file that a host wrote would give it: each list, record and text in it
/// is made anew, also one that stands in it twice.
fn written_anew(value: &Value) -> Value {
    match value {
        Value::Text(text) => Value::text(text.as_str()),
        Value::List(list) => Value::list(list.iter().map(written_anew).collect()),
        Value::Record(record) => {
            let mut anew = Record::default();
            for (name, field) in record.iter() {
                anew.set(name.as_str().into(), written_anew(field));
            }
            Value::Record(anew)
        }
        other => other.clone(),
    }
}

fn loaded(source: &str) -> Loaded {
    let place = r#"{"place": "run", "level": 3, "packs": ["desk"], "keeps": true, "parallel": 4}"#;
    let packs = vec![Pack::from_json(DESK).expect("the pack")];
    let host = Host::new(Place::from_json(place).expect("the place"), packs).expect("the host");
    load("held.cotl", source, &host, &mut NoFiles)
        .unwrap_or_else(|findings| panic!("{source}\n{findings:#?}"))
}

/// Goes on with a run to its end, and gives how it ended and what it counted. A run
/// that waits for a time is written down there and made again where `again` says so.
fn ended(loaded: &Loaded, mut run: Run, desk: &mut Desk, again: bool) -> (String, u64) {
    let mut needs = run.go(None, desk, &Ahead(0));
    loop {
        let answer = match needs {
            Needs::Call {
                id, action, args, ..
            } => (id, desk.answer(&action, &args)),
            Needs::Next { id, opens, .. } => {
                if let Some((_, args)) = opens {
                    args.iter().for_each(|value| desk.hold(value));
                    desk.open = (0, args[0].clone());
                }
                desk.open.0 += 1;
                let element = match &desk.open.1 {
                    Value::None => numbers(),
                    given => given.clone(),
                };
                desk.hold(&element);
                let more = desk.open.0 < 3;
                (
                    id,
                    if more {
                        Reply::Gave(element)
                    } else {
                        Reply::Ended
                    },
                )
            }
            // A use of an action of the file that the host does apart from the run.
            Needs::Use { id, of, .. } => {
                let mut run = loaded.start_apart(of).expect("the use");
                let reply = match run.go(None, desk, &Ahead(0)) {
                    Needs::Done(value) => {
                        desk.hold(&value);
                        Reply::Gave(value)
                    }
                    Needs::Failed(failure) => {
                        desk.hold(&failure.result);
                        Reply::Failed(failure)
                    }
                    other => panic!("the use needs {other:?}"),
                };
                (id, reply)
            }
            Needs::Wait { mut id, .. } | Needs::Until { mut id, .. } => {
                let record = Value::Record(run.written().expect("a run that waits for a time"));
                desk.hold(&record);
                if again {
                    let Value::Record(record) = written_anew(&record) else {
                        panic!("what is written down is a record")
                    };
                    run = loaded.resume(&record).expect("the run again");
                    let Some(Waiting::Time { id: asked, .. } | Waiting::Until { id: asked, .. }) =
                        run.waits()
                    else {
                        panic!("it waits for a time")
                    };
                    id = asked;
                }
                (id, Reply::Go)
            }
            Needs::Close { id, .. } => (id, Reply::Go),
            Needs::Done(value) => {
                let mut out = String::new();
                cotl_core::tools::ops::write(&value, &mut out);
                return (out, run.units());
            }
            other => panic!("the run needs {other:?}"),
        };
        needs = run.go(Some(answer), desk, &Ahead(0));
    }
}

/// A value of the file that is one of several records.
const DOOR: &str = "
record open { state: \"open\", path: text }
record shut { state: \"shut\" }
record door = open | shut
record house { of: door }
let front = door({state: \"open\", path: long})
";

/// How the action `main` of a file ends and what it counts, which is the same with a
/// host that holds and with one that lets go, by the engine alone, by the reference
/// alone and by both beside each other.
#[track_caller]
fn units(steps: &str) -> u64 {
    let source = format!(
        "keep log = [0]\naction same_of(x: list) {{ return x }}\naction falls(x: list) {{ fail {{code: \"broke\", message: \"it broke\", result: x}} }}\naction main(xs: list) {{\n{steps}\n}}{DOOR}"
    );
    let loaded = loaded(&source);
    let mut first = None;
    for holds in [false, true] {
        for by in ["engine", "reference", "both"] {
            let mut desk = Desk::new(holds);
            let mut args = Record::default();
            args.set("xs".into(), numbers());
            desk.hold(&Value::Record(args.clone()));
            let run = match by {
                "engine" => loaded.start_alone("main", args),
                "reference" => loaded.start_by_reference("main", args),
                _ => loaded.start_checked("main", args),
            };
            let mut run = run.expect("`main`");
            run.apart(2);
            let ran = ended(&loaded, run, &mut desk, false);
            let first = first.get_or_insert_with(|| ran.clone());
            assert_eq!(&ran, first, "holds: {holds}, by: {by}\n{steps}");
        }
    }
    first.expect("a run").1
}

/// Each way on which a value goes between a run and its host, and then a change of it.
const WAYS: &[&str] = &[
    // What a fact gave, and what it was asked with.
    "let a = words; set a += [1]; return len(a)",
    "let a = long; set a += \"1\"; return len(a)",
    "let a = [n for n in range(100)]; let b = same(a); set b += [1]; set a += [1]; return len(a)",
    "let a = [n for n in range(100)]; let n = size(a); set a += [1]; return n",
    // What an action was used with and what it gave, and what a failure carries.
    "let a = [n for n in range(100)]; echo a; set a += [1]; return len(a)",
    "let a = words; echo a as b; set a += [1]; set b += [1]; return len(a)",
    "let a = f\"{long}!\"; echo a as b; set a += \"1\"; set b += \"1\"; return len(a)",
    "echo words each n in range(3) concurrent 2 as all; set all += [1]; set all[0] += [1]; return len(all)",
    "let a = words; fails a else { let b = failed.result; set b += [1] }; set a += [1]; return len(a)",
    "echo none as b; set b += [1]; return len(b)",
    "fails none else { let b = failed.result; set b += [1] }; return 0",
    "echo none each n in range(3) concurrent 2 as all; set all[0] += [1]; return len(all)",
    "let a = [n for n in range(100)]; takes a each n in range(3) concurrent 2; set a += [1]; return len(a)",
    "let b = []; for n in range(3) { fails none else { set b += [1]; set b = failed.result } }; return len(b)",
    // What a use gave that the host did apart, and what its failure carries.
    "same_of xs each n in range(3) parallel 2 as all; set all[0] += [1]; return len(all)",
    "falls xs each n in range(3) parallel 2 else { let b = failed.result; set b += [1] }; return 0",
    "let b = []; for n in range(3) { falls xs each m in range(3) parallel 2 else { set b += [1]; set b = failed.result } }; return len(b)",
    "let b = []; for r in rows(none) { set b += [1]; set b = r }; return len(b)",
    "let b = []; for r in rows(none) take 1 { set b = r }; set b += [1]; return len(b)",
    // An element of a stream, and what it was opened with.
    "let n = 0; for r in rows(none) { let b = r; set b += [1]; set n += len(b) }; return n",
    "let a = [n for n in range(100)]; let n = 0; for r in rows(a) { let b = r; set b += [1]; set n += len(b) }; set a += [1]; return n",
    // What a file keeps.
    "set log += [1]; let a = log; set a += [1]; set log += a; return len(log)",
    "let a = [n for n in range(100)]; set log = a; set a += [1]; return len(a)",
    // What an action began with, and what goes through an action of the file.
    "same_of (xs) as a; let b = a; set a += [1]; set b += [1]; return len(a)",
    "let a = xs; set a += [1]; return len(a)",
    // What lies inside of what was given: a list, a field and the name of a field.
    "let a = table; set a.rows[0] += [1]; set a.rows += [1]; set a.n += 1; set a[\"m\"] = 1; return len(a.rows)",
    "let a = table; let b = a.rows[1]; set a.rows[1] = 0; set b += [1]; return len(b)",
    "let names = keys(table); let a = names[2]; set names = []; set a += \"1\"; return len(a)",
    // The parts of a text, whose texts are made when they are read.
    "let parts = split(long, \"b\"); echo parts; let a = parts[0]; set parts += [1]; set a += \"1\"; return len(a)",
    "echo split(long, \"zz\") as parts; let a = parts[0]; set parts = []; set a += \"1\"; return len(a)",
    "let parts = split(f\"{long}|{long}\", \"|\"); let a = parts[0]; echo parts; set parts = []; set a += \"1\"; return len(a)",
    // What was changed once is of the run alone, until it is handed over once more.
    "let a = words; set a += [1]; set a += [2]; echo a; set a += [3]; set a += [4]; return len(a)",
    // The numbers of a `range` that is written at a loop, of which no list is made: in steps
    // that are done as a whole and in those that wait, and in a call for each of them.
    "let a = []; for n in range(3, 40, 7) { set a += [n] }; echo a; set a += [1]; return a",
    "let a = []; for n in range(9) where n % 2 == 0 take 3 { set a += [n]; echo a }; return a",
    "let a = xs; for n in range(3, 0, -1) { wait 1s; set a += [n] }; return a",
    "echo n each n in range(2, 5) concurrent 2 as all; set all += [1]; return all",
    "same_of [n] each n in range(3) where n > 0 parallel 2 as all; set all[0] += [1]; return all",
    // A wait for a time, at which the host has the run written down.
    "let a = [n for n in range(100)]; let b = a; wait 1s; set a += [1]; set b += [1]; return len(a)",
    // The value of a `match` in a part that waits: one of the file, one that lies in a name, and
    // one that the part changes.
    "match front { open { wait 1s; return front.path }; shut { return 0 } }",
    "let s = house({of: front}); match s.of { open { wait 1s; return s.of.path }; shut { return 0 } }",
    "let s = front; match s { open { wait 1s; let p = s.path; set s = shut({state: \"shut\"}); wait 1s; return p }; shut pass }; return 0",
    "let s = front; match s { open { let p = s.path; set s = shut({state: \"shut\"}); wait 1s; set p += \"1\"; return p }; shut pass }; return s",
    "for n in range(2) { match front { open { wait 1s; echo front.path; wait 1s; echo front.path }; else pass } }; return 0",
    "match front { open { match front { open { wait 1s; return front.path }; shut pass } }; shut pass }; return 0",
];

#[test]
fn a_run_counts_the_same_whatever_its_host_holds() {
    for steps in WAYS {
        units(steps);
    }
}

/// What was handed over counts whole at the first change after it, and what is added
/// alone after that.
#[test]
fn a_value_that_was_handed_over_counts_whole_once() {
    let made = "let a = [n for n in range(100)]";
    let one =
        units(&format!("{made}; set a += [1]; return 0")) - units(&format!("{made}; return 0"));
    let after = |before: &str| {
        let more = |sets: &str| units(&format!("{before}{sets}; return 0"));
        let (none, first, second) = (
            more(""),
            more("; set a += [1]"),
            more("; set a += [1]; set a += [1]"),
        );
        (first - none, second - first)
    };
    assert_eq!(after(made), (one, one));
    assert_eq!(after(&format!("{made}; echo a")), (one + 100, one));
    assert_eq!(after("let a = words"), (one + 100, one));
    assert_eq!(after("let a = same(words)"), (one + 100, one));
    assert_eq!(after("echo words as a"), (one + 100, one));
}

/// So does a text, whether the host holds it still or not, and also where it was asked between
/// the two whether each of its characters is one byte.
#[test]
fn a_text_that_was_handed_over_counts_whole_once() {
    let made = "let t = join([\"0123456789abcdef\" for n in range(400)], \"\")";
    let one =
        units(&format!("{made}; set t += \"1\"; return 0")) - units(&format!("{made}; return 0"));
    let after = |before: &str| {
        let more = |sets: &str| units(&format!("{before}{sets}; return 0"));
        let (none, first, second) = (
            more(""),
            more("; set t += \"1\""),
            more("; set t += \"1\"; set t += \"1\""),
        );
        (first - none, second - first)
    };
    assert_eq!(after(made), (one, one));
    assert_eq!(after(&format!("{made}; echo t")), (one + 100, one));
    assert_eq!(
        after(&format!("{made}; echo t; let n = find(t, \"f\")")),
        (one + 100, one)
    );
    assert_eq!(
        after(&format!("{made}; let n = find(t, \"f\"); echo t")),
        (one + 100, one)
    );
    assert_eq!(
        after(&format!("{made}; echo t as t2; set t = t2; set t2 = 0")),
        (one + 100, one)
    );
}

/// Actions that wait: always, where the first of the elements is the one that is given,
/// and one that fails at its first use.
const LATE: &str = "action same_of_late(x: list) { wait 1s; return x }
action same_of_at(x: list, at: int) { if x[0] == at { wait 1s }; return x }
action more_of_at(x: list, at: int) { if x[0] == at { wait 1s }; return x + [1] }
action at_second(x: list) { once none; return x }";

/// What a run holds at a wait for a time, and a change of it after the wait.
const WAITS: &[&str] = &[
    "let a = [n for n in range(100)]; let b = a; wait 1s; set a += [1]; set b += [1]; return len(a)",
    "let a = [n for n in range(100)]; wait until ready up to 9s; set a += [1]; return len(a)",
    "let a = [[n for n in range(100)] for m in range(2)]; let b = a[1]; wait 1s; set a[0] += [1]; set a[1] += [1]; set b += [1]; return len(a)",
    "let b = []; for x in [[n for n in range(100)] for m in range(3)] { wait 1s; set b += [1]; set b = x }; return len(b)",
    "same_of_late [n for n in range(100)] each m in range(3) as all; set all[0] += [1]; set all[2] += [1]; return len(all)",
    // A wait before the last of what is gone through, and after the first of what is made.
    "let b = []; for x in [[m] + [n for n in range(100)] for m in range(3)] { if x[0] == 0 { wait 1s }; if x[0] == 1 { set b = x } }; set b += [1]; return len(b)",
    "same_of_at (x) at=0 each x in [[m] + [n for n in range(100)] for m in range(3)] as all; set all[1] += [1]; set all[2] += [1]; return len(all)",
    "more_of_at (x) at=2 each x in [[m] + [n for n in range(100)] for m in range(3)] as all; set all[0] += [1]; set all[1] += [1]; return len(all)",
    // An action of the file that is tried again after a wait.
    "at_second [n for n in range(100)] retry 2 wait 1s as a; set a += [1]; return len(a)",
    "same_of_late [n for n in range(100)] as a; set a += [1]; return len(a)",
    "let a = [n for n in range(100)]; echo a retry 2 wait 1s as b; set a += [1]; set b += [1]; return len(b)",
    "fails [n for n in range(100)] retry 2 wait 1s else { let b = failed.result; set b += [1] }; return 0",
];

/// A run that was made again from what was written down at a wait counts what one counts
/// that went on, whether the host holds what was written or not.
#[test]
fn a_run_made_again_counts_what_one_counts_that_went_on() {
    for steps in WAITS {
        let source = format!("{LATE}\naction main() {{\n{steps}\n}}");
        let loaded = loaded(&source);
        let mut first = None;
        for (holds, again) in [(false, false), (false, true), (true, false), (true, true)] {
            for by in ["engine", "both"] {
                let run = match by {
                    "engine" => loaded.start_alone("main", Record::default()),
                    _ => loaded.start_checked("main", Record::default()),
                };
                let ran = ended(&loaded, run.expect("`main`"), &mut Desk::new(holds), again);
                let first = first.get_or_insert_with(|| ran.clone());
                assert_eq!(
                    &ran, first,
                    "holds: {holds}, again: {again}, by: {by}\n{steps}"
                );
            }
        }
    }
}

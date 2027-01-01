//! A run that waits, written down and made again (RFC 0017, "The language: rules"):
//! at every wait and at every call a host of the test writes the run down, lets it go,
//! and makes it again from what was written, as a host that starts again does. Such a
//! run does what the run that was never written down does.

use std::sync::atomic::{AtomicBool, Ordering};

use cotl_core::{
    Ahead, Facts, Failure, FailureCode, Fallible, Files, Host, Loaded, Needs, Pack, Place, Record,
    Reply, Run, Sent, UseError, Used, Value, Waiting, load,
};

const DESK: &str = r#"{
  "pack": "desk",
  "version": 1,
  "facts": [{"name": "ticks", "type": {"type": "integer"}}],
  "actions": [
    {"name": "note", "main": "text",
     "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}},
    {"name": "flaky", "main": "text",
     "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}
  ],
  "events": [{"name": "tick"}]
}"#;

struct NoFiles;

impl Files for NoFiles {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Err(format!("no file `{path}`").into())
    }
}

fn host(calls: u32) -> Host {
    host_with(100_000, calls)
}

fn host_with(units: u64, calls: u32) -> Host {
    let place = format!(
        "{{\"place\": \"rules\", \"level\": 3, \"packs\": [\"desk\"], \"keeps\": true, \"units\": {units}, \"calls\": {calls}}}"
    );
    let packs = vec![Pack::from_json(DESK).expect("the pack")];
    Host::new(Place::from_json(&place).expect("the place"), packs).expect("the host")
}

fn loaded_at(source: &str, calls: u32) -> Loaded {
    load("rules.cotl", source, &host(calls), &mut NoFiles)
        .unwrap_or_else(|findings| panic!("{source}\n{findings:#?}"))
}

fn loaded(source: &str) -> Loaded {
    loaded_at(source, 100)
}

/// The desk: a number that moves each time a time passes, and what was kept.
struct Desk {
    ticks: i64,
    kept: Vec<(String, Value)>,
}

impl Facts for Desk {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        match name {
            "ticks" => Ok(Value::Int(self.ticks)),
            _ => Err(Failure::new(
                FailureCode::NotThere,
                format!("no fact `{name}`"),
            )),
        }
    }

    fn kept(&mut self, _: &str, name: &str) -> Option<Value> {
        let found = self.kept.iter().find(|(of, _)| of == name);
        found.map(|(_, value)| value.clone())
    }

    fn keep(&mut self, _: &str, name: &str, value: Value, _: u64) -> Fallible<()> {
        self.kept.retain(|(of, _)| of != name);
        self.kept.push((name.to_owned(), value));
        Ok(())
    }
}

fn written(value: &Value) -> String {
    let mut out = String::new();
    cotl_core::tools::ops::write(value, &mut out);
    out
}

/// What was written down, as a host writes it to a file and reads it again.
fn through_a_file(record: &Record) -> Record {
    let mut bytes = Vec::new();
    Sent::of(&Value::Record(record.clone())).write(&mut bytes);
    let mut rest = &bytes[..];
    match Sent::read(&mut rest).map(Sent::into_value) {
        Some(Value::Record(read)) if rest.is_empty() => read,
        other => panic!("what was written is read as {other:?}"),
    }
}

/// Sets the first rule of a file off and plays it to its end. Each call is a line of
/// what is given back, each wait as well, and the last line is how the run ended.
/// `flaky` fails as many times as its text says before it gives, and a `wait until`
/// is told so many times that a fact changed before it is told that its limit has
/// passed. With `again`, the run is written down and made again at every call and at
/// every wait: how often that was done at a wait is given back too, and the units that
/// the run counted.
fn played(loaded: &Loaded, again: bool, changes: u32) -> (Vec<String>, u32, u64) {
    let mut desk = Desk {
        ticks: 0,
        kept: Vec::new(),
    };
    let mut lines = Vec::new();
    let mut made_again = 0;
    let mut tried: Vec<(String, i64)> = Vec::new();
    let mut told = 0;
    let mut run: Run = loaded
        .set_off(0, None, Record::default())
        .expect("the rule");
    let mut answer = None;
    loop {
        let needs = run.go(answer.take(), &mut desk, &Ahead(0));
        // A run that awaits an action is written down where the call is no deferred one.
        if let Needs::Call { deferred, .. } = &needs {
            assert_eq!(run.written().is_some(), !deferred, "at a call");
        }
        let mut of_call = None;
        let (id, reply) = match needs {
            Needs::Call {
                id,
                action,
                args,
                at,
                deferred,
                ..
            } => {
                of_call = (!deferred).then(|| (action.clone(), args.clone(), at));
                let text = match args.get_str("text") {
                    Some(Value::Text(text)) => text.as_str().to_owned(),
                    _ => String::new(),
                };
                lines.push(format!("{action} {text}"));
                let reply = if &*action == "flaky" {
                    // `2 name` fails twice, and then gives.
                    let fails: i64 = text
                        .split(' ')
                        .next()
                        .and_then(|n| n.parse().ok())
                        .unwrap_or(0);
                    let at = match tried.iter().position(|(of, _)| *of == text) {
                        Some(at) => at,
                        None => {
                            tried.push((text.clone(), 0));
                            tried.len() - 1
                        }
                    };
                    tried[at].1 += 1;
                    if tried[at].1 <= fails {
                        Reply::Failed(Failure::new(FailureCode::Failed, format!("no {text}")))
                    } else {
                        Reply::Gave(Value::text(format!("gave {text}")))
                    }
                } else {
                    Reply::Gave(Value::None)
                };
                (id, reply)
            }
            Needs::Wait {
                id,
                time,
                again: every,
                ..
            } => {
                lines.push(format!(
                    "wait {}{}",
                    time.0,
                    if every { " every" } else { "" }
                ));
                desk.ticks += 1;
                (id, Reply::Go)
            }
            Needs::Until { id, limit, .. } => {
                lines.push(format!("until {}", limit.0));
                desk.ticks += 1;
                told += 1;
                let reply = if told > changes {
                    Reply::AtLimit
                } else {
                    Reply::Go
                };
                (id, reply)
            }
            Needs::Done(value) => {
                lines.push(format!("done {}", written(&value)));
                return (lines, made_again, run.units());
            }
            Needs::Failed(failure) => {
                lines.push(format!(
                    "failed {}: {}",
                    failure.code.as_str(),
                    failure.message
                ));
                return (lines, made_again, run.units());
            }
            Needs::Stopped => {
                lines.push("stopped".to_owned());
                return (lines, made_again, run.units());
            }
            other => panic!("the run asked for {other:?}"),
        };
        let mut id = id;
        let is_call = matches!(reply, Reply::Gave(_) | Reply::Failed(_));
        if again && (!is_call || of_call.is_some()) {
            // The run is written down, let go, and made again.
            let record = run
                .written()
                .expect("a run that waits for a time or for one answer is written down");
            let record = through_a_file(&record);
            let mut made = loaded
                .resume(&record)
                .unwrap_or_else(|why| panic!("{why}\n{}", written(&Value::Record(record.clone()))));
            // What is made again is written down as what it was made of.
            let anew = made.written().expect("the run that was made again waits");
            assert_eq!(
                written(&Value::Record(anew)),
                written(&Value::Record(record)),
                "a run that was made again is written as another"
            );
            id = match (made.waits().expect("it waits"), of_call) {
                (Waiting::Time { id, .. } | Waiting::Until { id, .. }, None) => {
                    made_again += 1;
                    id
                }
                (
                    Waiting::Call {
                        id,
                        action,
                        args,
                        at,
                        ..
                    },
                    Some((asked, with, stands)),
                ) => {
                    // It is the same call, and it is not asked for a second time.
                    assert_eq!((action, at), (asked, stands));
                    let (args, with) = (Value::Record(args), Value::Record(with));
                    assert_eq!(written(&args), written(&with));
                    assert_eq!(made.calls(), run.calls());
                    let needs = made.go(None, &mut desk, &Ahead(0));
                    assert!(matches!(needs, Needs::Answers), "{needs:?}");
                    id
                }
                (waits, _) => panic!("the run waits for {waits:?}"),
            };
            run = made;
        }
        answer = Some((id, reply));
    }
}

/// The run that is written down at every wait does what the other does, and was
/// written down so many times.
fn the_same(source: &str, changes: u32, times: u32) -> Vec<String> {
    let loaded = loaded(source);
    let (plain, none, units) = played(&loaded, false, changes);
    let (again, made, units_again) = played(&loaded, true, changes);
    assert_eq!(none, 0);
    assert_eq!(plain, again, "{source}");
    assert_eq!(units, units_again, "{source}");
    assert_eq!(made, times, "{plain:#?}");
    plain
}

#[test]
fn a_wait_among_blocks_and_loops() {
    let lines = the_same(
        r#"on tick {
  let total = 0
  note "begin"
  for x in [1, 2, 3, 4] where x != 2 take 2 {
    let twice = x * 2
    if x > 0 {
      wait 1s
      set total += twice
    }
    note f"x {x} total {total}"
  }
  let left = 2
  while left > 0 {
    wait 2s
    set left = left - 1
  }
  note f"end {total} {ticks}"
}
"#,
        0,
        4,
    );
    assert_eq!(
        lines,
        [
            "note begin",
            "wait 1000000",
            "note x 1 total 2",
            "wait 1000000",
            "note x 3 total 8",
            "wait 2000000",
            "wait 2000000",
            "note end 8 4",
            "done none"
        ]
    );
}

/// No list is made of a `range` that is written at a loop, and what is written down of the
/// run has one, as that of any other loop has. With it the run goes on where it was, and
/// counts as one whose list was made does.
#[test]
fn a_wait_in_a_loop_over_a_range() {
    let source = r#"on tick {
  for x in range(5, 0, -2) {
    for y in range(9223372036854775806, 9223372036854775807) take 3 {
      wait 1s
      note f"{x} {y}"
    }
  }
  note text(n) each n in range(3) where n != 1
}
"#;
    let lines = the_same(source, 0, 3);
    let last = "9223372036854775806";
    assert_eq!(
        lines,
        [
            "wait 1000000",
            &format!("note 5 {last}"),
            "wait 1000000",
            &format!("note 3 {last}"),
            "wait 1000000",
            &format!("note 1 {last}"),
            "note 0",
            "note 2",
            "done none"
        ]
    );
    let loaded = loaded(source);
    let mut desk = desk();
    let mut run = (loaded.set_off(0, None, Record::default())).expect("the rule");
    let needs = run.go(None, &mut desk, &Ahead(0));
    assert!(matches!(needs, Needs::Wait { .. }), "{needs:?}");
    let record = written(&Value::Record(run.written().expect("it waits for a time")));
    for part in [
        "list: [5, 3, 1], next: 1, done: 1, take: none".to_owned(),
        format!("list: [{last}], next: 1, done: 1, take: 3"),
    ] {
        assert!(record.contains(&part), "{part}: {record}");
    }
}

/// A loop that waits for nothing but its host is done in a row of the engine, which stops at
/// each use. What is written of a run that waits in the middle of one is what is written where
/// each step is done alone, and with it the run goes on where it was.
#[test]
fn a_call_in_loops_that_await_nothing_else() {
    let source = r#"on tick {
  let seen = 0
  for x in [1, 2, 3, 4, 5] where x != 2 {
    flaky f"0 a{x}" as got
    set seen += len(got)
    if x == 4 { break }
  }
  for n in range(3) { note f"up {n}" }
  for n in range(9, 0, -4) take 2 { note f"down {n}" }
  for n in range(0, 100) where n % 7 == 3 take 2 {
    let left = 2
    while left > 0 {
      set left = left - 1
      if left == 1 { continue }
      note f"{n} {left}"
    }
  }
  tell 5 as told
  note f"{seen} {told}"
}
action tell(most: int) {
  for x in ["b", "c"] {
    for n in range(most) {
      flaky f"0 {x}{n}" as got
      if n == 1 and x == "c" { return got }
      if n == 2 { break }
    }
  }
}
"#;
    assert_eq!(
        the_same(source, 0, 0),
        [
            "flaky 0 a1",
            "flaky 0 a3",
            "flaky 0 a4",
            "note up 0",
            "note up 1",
            "note up 2",
            "note down 9",
            "note down 5",
            "note 3 0",
            "note 10 0",
            "flaky 0 b0",
            "flaky 0 b1",
            "flaky 0 b2",
            "flaky 0 c0",
            "flaky 0 c1",
            "note 27 gave 0 c1",
            "done none"
        ]
    );
}

/// What is written of a loop is where it stands: the whole list, and also that of a `range` at
/// the ends of the ints, after whose last number there is none.
#[test]
fn what_is_written_of_loops_that_wait_for_their_host() {
    let least = "-9223372036854775807 - 1";
    for (list, whole) in [
        ("[4, 5, 6]".to_owned(), "[4, 5, 6]"),
        ("range(7, 0, -3)".to_owned(), "[7, 4, 1]"),
        ("range(3, 4)".to_owned(), "[3]"),
        (
            "range(9223372036854775804, 9223372036854775807, 2)".to_owned(),
            "[9223372036854775804, 9223372036854775806]",
        ),
        (
            format!("range(-9223372036854775805, {least}, -2)"),
            "[-9223372036854775805, -9223372036854775807]",
        ),
        (
            format!("range({least}, 9223372036854775807, 4611686018427387904)"),
            "[-9223372036854775808, -4611686018427387904, 0, 4611686018427387904]",
        ),
        (
            format!("range({least}, 9223372036854775807, 9223372036854775807)"),
            "[-9223372036854775808, -1, 9223372036854775806]",
        ),
    ] {
        // Of all of them, without the first, and of two at the most.
        let elements = whole.split(", ").count();
        for (more, done, take) in [
            ("", 0, "none"),
            (" where x != whole[0]", 1, "none"),
            (" take 2", 0, "2"),
        ] {
            let source = format!(
                "on tick {{\n  let whole = {whole}\n  for x in {list}{more} {{ note text(x) }}\n}}\n"
            )
            .replace("-9223372036854775808", &format!("({least})"));
            let loaded = loaded(&source);
            let mut desk = desk();
            let mut run = (loaded.set_off(0, None, Record::default())).expect("the rule");
            let mut answer = None;
            let mut next = done;
            while let Needs::Call { id, .. } = run.go(answer.take(), &mut desk, &Ahead(0)) {
                next += 1;
                let record = written(&Value::Record(run.written().expect("it waits for a call")));
                let part = format!(
                    "list: {whole}, next: {next}, done: {}, take: {take}",
                    next - done
                );
                assert!(record.contains(&part), "{part}: {record}");
                answer = Some((id, Reply::Gave(Value::None)));
            }
            let most = if take == "2" {
                elements.min(2)
            } else {
                elements
            };
            assert_eq!(next, most, "{source}");
        }
    }
}

/// What a run says of its names where it waits, each as `NAME=VALUE`, for each call and each
/// wait in turn, which are given what they ask.
fn names_at_each_wait(run: Option<Run>) -> Vec<String> {
    let (mut run, mut desk, mut answer) = (run.expect("the rule"), desk(), None);
    let mut all = Vec::new();
    loop {
        let (id, reply) = match run.go(answer.take(), &mut desk, &Ahead(0)) {
            Needs::Call { id, args, .. } => {
                let gave = args.get_str("text").cloned().unwrap_or(Value::None);
                (id, Reply::Gave(gave))
            }
            Needs::Wait { id, .. } => (id, Reply::Go),
            Needs::Until { id, .. } => (id, Reply::AtLimit),
            Needs::Done(_) => return all,
            other => panic!("the run asked for {other:?}"),
        };
        let written = run.written().expect("it waits for one answer");
        let Some(Value::List(uses)) = written.get_str("uses") else {
            panic!("{written:?}");
        };
        let Some(Value::Record(of)) = uses.get(0) else {
            panic!("{written:?}");
        };
        let Some(Value::List(names)) = of.get_str("names") else {
            panic!("{written:?}");
        };
        // The event and its name are the parameters of every rule.
        let names = (0..names.len()).skip(2).map(|at| match names.get(at) {
            Some(Value::Record(named)) => format!(
                "{}={}",
                shown(named.get_str("name").expect("its name")),
                shown(named.get_str("value").expect("its value"))
            ),
            other => panic!("{other:?}"),
        });
        all.push(names.collect::<Vec<_>>().join(" "));
        answer = Some((id, reply));
    }
}

fn shown(value: &Value) -> String {
    match value {
        Value::Text(text) => text.as_str().to_owned(),
        other => written(other),
    }
}

/// What is written down has the names that the steps after the wait may read, each as the text
/// gives it: a bool is a bool, and one that a turn before gave, or a block that has ended, is
/// none of them. It is the same where a loop has a row that stops for the host, where its steps
/// go one at a time since a `wait` stands in it, and by the reference.
#[test]
fn the_names_that_are_written_are_those_that_may_be_read() {
    let ways: [(&str, &[&str]); 8] = [
        (
            "for n in range(3) {\n note text(n)\n let later = n + 10\n }",
            &["n=0", "n=1", "n=2"],
        ),
        (
            "for n in range(3) {\n if n == 0 {\n let is_first = true\n let list = [n]\n }\n \
             note text(n)\n }\n note \"end\"",
            &["n=0", "n=1", "n=2", ""],
        ),
        (
            "let odd = false\n let sum = 0\n for n in [1, 2] {\n set odd = n % 2 == 1\n \
             set sum += n\n note text(n) as got\n note got\n }\n note f\"{odd} {sum}\"",
            &[
                "odd=true sum=1 n=1",
                "odd=true sum=1 n=1 got=1",
                "odd=false sum=3 n=2",
                "odd=false sum=3 n=2 got=2",
                "odd=false sum=3",
            ],
        ),
        (
            "for a in range(2) {\n for b in range(2) {\n let c = b > 0\n while c {\n \
             note \"in\"\n break\n }\n let d = 1\n }\n note \"out\"\n }",
            &["a=0 b=1 c=true", "a=0", "a=1 b=1 c=true", "a=1"],
        ),
        (
            "for n in [1, 2] {\n let one = n\n if n == 2 {\n let two = n\n note \"a\"\n } \
             else {\n let three = n\n note \"b\"\n }\n let four = n\n }",
            &["n=1 one=1 three=1", "n=2 one=2 two=2"],
        ),
        (
            "note \"a\" as got else {\n note \"b\"\n }\n let n = 0\n while n < 2 {\n \
             set n += 1\n note got\n let got_too = n\n }",
            &["", "got=a n=1", "got=a n=2"],
        ),
        (
            "let n = 0\n for i in range(2) {\n match n {\n none {\n set n = 1\n }\n \
             else {\n set n += 2\n note \"a\"\n }\n }\n }",
            &["n=2 i=0", "n=4 i=1"],
        ),
        (
            "let c = {kind: \"one\", by: 1}\n for i in range(2) {\n match c {\n none pass\n \
             else {\n note \"a\"\n }\n }\n }",
            &[
                "c={kind: \"one\", by: 1} i=0",
                "c={kind: \"one\", by: 1} i=1",
            ],
        ),
    ];
    for (steps, names) in ways {
        let source = format!("on tick {{\n {steps}\n}}\n");
        let with = loaded(&source);
        assert_eq!(
            names_at_each_wait(with.set_off(0, None, Record::default())),
            names,
            "{steps}"
        );
        // With a wait before each call, which has the same names and leaves no loop a row.
        let slow = source.replace(" note ", " wait 1s\n note ");
        let twice: Vec<&str> = names.iter().flat_map(|names| [*names; 2]).collect();
        let slow_too = loaded(&slow);
        let at_each = names_at_each_wait(slow_too.set_off(0, None, Record::default()));
        assert_eq!(at_each, twice, "{slow}");
    }
    // The name of an `each` is one while its uses go on.
    let each =
        loaded("on tick {\n note text(x) each x in [1, 2] as all\n note text(len(all))\n}\n");
    let names = names_at_each_wait(each.set_off(0, None, Record::default()));
    assert_eq!(names, ["x=1", "x=2", "all=[\"1\", \"2\"]"]);
    // And `failed` in the block after an `else`, for as long as that is open.
    let waits = loaded(
        "on tick {\n for n in [1, 2] {\n wait until n > 2 up to 1s else {\n \
         let code = failed.code\n note code\n }\n }\n}\n",
    );
    let names = names_at_each_wait(waits.set_off(0, None, Record::default()));
    let inside = |n: u32| {
        format!(
            "n={n} failed={{code: \"timeout\", message: \"the value of `wait until` did not hold \
             within its limit\", final: false}} code=timeout"
        )
    };
    assert_eq!(names, ["n=1", &inside(1), "n=2", &inside(2)]);
    let calls = loaded(
        "on tick {\n for n in [1, 2] {\n flaky f\"9 {n}\" as got else {\n note \"else\"\n }\n }\n}\n",
    );
    let mut run = (calls.set_off(0, None, Record::default())).expect("the rule");
    let (mut desk, mut answer, mut seen) = (desk(), None, Vec::new());
    while let Needs::Call { id, action, .. } = run.go(answer.take(), &mut desk, &Ahead(0)) {
        let record = written(&Value::Record(run.written().expect("written")));
        seen.push(record.contains("name: \"failed\""));
        answer = Some((
            id,
            if &*action == "flaky" {
                Reply::Failed(Failure::new(FailureCode::Failed, "no"))
            } else {
                Reply::Gave(Value::None)
            },
        ));
    }
    assert_eq!(seen, [false, true, false, true]);
}

/// So a text whose lines after the wait have changed takes a run that has been there before,
/// where those lines gave a name.
#[test]
fn a_name_that_the_text_gives_after_a_wait_may_go_from_it() {
    for wait in ["note text(n)", "wait 1s"] {
        let of = |later: &str| {
            loaded(&format!(
                "on tick {{\n  for n in range(3) {{\n    {wait}\n{later}    note f\"{{n}}\"\n  }}\n}}\n"
            ))
        };
        let first = of("    let twice = n * 2\n");
        let (mut desk, zone) = (desk(), &Ahead(0));
        let mut run = first.set_off(0, None, Record::default()).expect("the rule");
        let mut answer = None;
        // To the wait of the second turn.
        for _ in 0..3 {
            answer = Some(match run.go(answer.take(), &mut desk, zone) {
                Needs::Call { id, .. } => (id, Reply::Gave(Value::None)),
                Needs::Wait { id, .. } => (id, Reply::Go),
                other => panic!("the run asked for {other:?}"),
            });
        }
        let record = run.written().expect("written");
        for later in ["    let twice = n * 2\n", "", "    let other = 1\n"] {
            let again = of(later);
            if let Err(why) = again.resume(&record) {
                panic!("{wait}, {later:?}: {why}");
            }
        }
    }
}

/// The names of a rule lie with the row of a loop while that waits, and the event is given all
/// the same.
#[test]
fn the_event_of_a_run_that_waits_in_a_loop() {
    let source = "on tick {\n  for n in range(2) { note f\"{event_name} {n} {len(event)}\" }\n}\n";
    let loaded = loaded(source);
    let mut desk = desk();
    let mut event = Record::default();
    event.set("by".into(), Value::Int(3));
    let mut run = (loaded.set_off(0, None, event)).expect("the rule");
    let mut lines = Vec::new();
    let mut answer = None;
    while let Needs::Call { id, args, .. } = run.go(answer.take(), &mut desk, &Ahead(0)) {
        lines.push(text_of(&args));
        let (name, fields) = cotl_core::tools::event_of(&run).expect("the event");
        assert_eq!(name.as_str(), "tick");
        assert_eq!(written(&Value::Record(fields.clone())), "{by: 3}");
        answer = Some((id, Reply::Gave(Value::None)));
    }
    assert_eq!(lines, ["tick 0 1", "tick 1 1"]);
}

/// A part reads the fields of the value that its `match` has computed, also once the run was
/// written down in it and made again: the value goes with the run, though no name of the steps
/// holds it.
#[test]
fn a_wait_in_a_part_of_a_match() {
    let lines = the_same(
        r#"record open { state: "open", path: text }
record shut { state: "shut", at: int }
record door = open | shut
let front = door({state: "open", path: "/a"})
let back = door({state: "shut", at: 4})
on tick {
  match front {
    open {
      wait 1s
      note front.path
      match back {
        shut { wait 2s; note f"{front.path} {back.at}" }
        open pass
      }
      wait 1s
      note front.path
    }
    shut pass
  }
  let own = front
  match own {
    open { wait 1s; note own.path; set own = back; wait 1s }
    shut pass
  }
  note own.state
}
"#,
        0,
        5,
    );
    assert_eq!(
        lines,
        [
            "wait 1000000",
            "note /a",
            "wait 2000000",
            "note /a 4",
            "wait 1000000",
            "note /a",
            "wait 1000000",
            "note /a",
            "wait 1000000",
            "note shut",
            "done none"
        ]
    );
}

#[test]
fn a_wait_inside_the_actions_that_a_rule_uses() {
    let lines = the_same(
        r#"action slow(n: int, by: int = 2) {
  let before = n
  wait 1s
  note f"slow {before}"
  return n * by
}

action twice(n: int) {
  slow n as once
  slow once by=3 as more
  return [once, more]
}

on tick {
  twice 2 as both
  note f"{both[0]} {both[1]}"
  slow 5 each x in [1, 2] as all
  note json.text(all)
}
"#,
        0,
        4,
    );
    assert_eq!(
        lines,
        [
            "wait 1000000",
            "note slow 2",
            "wait 1000000",
            "note slow 4",
            "note 4 12",
            "wait 1000000",
            "note slow 5",
            "wait 1000000",
            "note slow 5",
            "note [10, 10]",
            "done none"
        ]
    );
}

#[test]
fn a_wait_after_an_else_reads_what_failed() {
    let lines = the_same(
        r#"on tick {
  flaky "9 once" else {
    wait 1s
    note f"after {failed.code}: {failed.message}"
  }
  flaky f"9 each {x}" each x in [1, 2] as all else {
    wait 2s
    note f"each {failed.message}"
  }
  note json.text(all)
}
"#,
        0,
        2,
    );
    assert_eq!(
        lines,
        [
            "flaky 9 once",
            "wait 1000000",
            "note after failed: no 9 once",
            "flaky 9 each 1",
            "wait 2000000",
            "note each no 9 each 1",
            "note null",
            "done none"
        ]
    );
}

#[test]
fn the_time_between_two_tries_of_a_call() {
    let lines = the_same(
        r#"on tick {
  flaky "2 thing" retry 3 wait 1s as gave
  note gave
  flaky f"1 of {x}" retry 1 wait 2s each x in ["a", "b"] as all
  note json.text(all)
  flaky "5 never" retry 2 wait 1s else {
    note f"gave up: {failed.message}"
  }
}
"#,
        0,
        6,
    );
    assert_eq!(
        lines,
        [
            "flaky 2 thing",
            "wait 1000000",
            "flaky 2 thing",
            "wait 1000000",
            "flaky 2 thing",
            "note gave 2 thing",
            "flaky 1 of a",
            "wait 2000000",
            "flaky 1 of a",
            "flaky 1 of b",
            "wait 2000000",
            "flaky 1 of b",
            "note [\"gave 1 of a\", \"gave 1 of b\"]",
            "flaky 5 never",
            "wait 1000000",
            "flaky 5 never",
            "wait 1000000",
            "flaky 5 never",
            "note gave up: no 5 never",
            "done none"
        ]
    );
}

#[test]
fn what_was_put_off_is_done_once_after_the_wait() {
    let lines = the_same(
        r#"on tick {
  defer { note "tidy outer" }
  note "begin"
  if true {
    defer { note "tidy inner" }
    wait 1s
    defer { note "tidy late" }
    note "inside"
  }
  wait 1s
  note "end"
}
"#,
        0,
        2,
    );
    assert_eq!(
        lines,
        [
            "note begin",
            "wait 1000000",
            "note inside",
            "note tidy late",
            "note tidy inner",
            "wait 1000000",
            "note end",
            "note tidy outer",
            "done none"
        ]
    );
}

#[test]
fn a_wait_until_and_the_block_after_its_else() {
    let source = r#"on tick {
  wait until ticks >= 3 up to 10s else {
    note f"gave up at {ticks}: {failed.code}"
    wait 1s
    note "after"
  }
  note f"on {ticks}"
}
"#;
    // The value holds at the third look, and the limit is never told.
    let lines = the_same(source, 9, 3);
    assert_eq!(
        lines,
        [
            "until 10000000",
            "until 10000000",
            "until 10000000",
            "note on 3",
            "done none"
        ]
    );
    // The limit is told at the second look.
    let lines = the_same(source, 1, 3);
    assert_eq!(
        lines,
        [
            "until 10000000",
            "until 10000000",
            "note gave up at 2: timeout",
            "wait 1000000",
            "note after",
            "note on 3",
            "done none"
        ]
    );
}

#[test]
fn the_waits_of_held_and_of_every() {
    // The condition holds until three times have passed.
    let lines = the_same(
        r#"on tick held 5s every 2s when ticks < 4 {
  note f"again at {ticks}"
  wait 1s
}
"#,
        0,
        5,
    );
    assert_eq!(
        lines,
        [
            "until 5000000",
            "note again at 1",
            "wait 1000000",
            "wait 2000000 every",
            "note again at 3",
            "wait 1000000",
            "wait 2000000 every",
            "done none"
        ]
    );
}

#[test]
fn the_calls_of_the_place_are_counted_on() {
    let source = "on tick {\n  note \"one\"\n  note \"two\"\n  wait 1s\n  note \"three\"\n  note \"four\"\n}\n";
    let loaded = loaded_at(source, 3);
    let (plain, _, units) = played(&loaded, false, 0);
    let (again, made, units_again) = played(&loaded, true, 0);
    assert_eq!(units, units_again);
    assert_eq!(made, 1);
    assert_eq!(plain, again);
    assert_eq!(
        plain.last().map(String::as_str),
        Some("failed limit: the run passed the limit of 3 calls")
    );
}

/// What a run has counted since it last waited counts on where it is made again at a
/// call: it comes to the limit of the place at the same step.
#[test]
fn the_units_since_the_last_wait_are_counted_on() {
    let source = "on tick {\n  note \"begin\"\n  wait 1s\n  for n in range(40) {\n    let sum = sum(range(n))\n    note f\"{n} {sum}\"\n  }\n}\n";
    let loaded = load("rules.cotl", source, &host_with(700, 100), &mut NoFiles).expect("the file");
    let (plain, _, units) = played(&loaded, false, 0);
    let (again, made, units_again) = played(&loaded, true, 0);
    assert_eq!(made, 1);
    assert_eq!((&plain, units), (&again, units_again));
    let last = plain.last().expect("an end");
    assert!(last.starts_with("failed limit: "), "{last}");
    // The limit came within the loop: neither at once nor by its calls.
    assert!((10..40).contains(&plain.len()), "{plain:#?}");
}

#[test]
fn a_text_that_is_no_longer_the_same_has_no_such_step() {
    let source =
        "on tick {\n  let n = 1\n  for x in [1, 2] {\n    wait 1s\n    note f\"{n} {x}\"\n  }\n}\n";
    let first = loaded(source);
    let mut desk = Desk {
        ticks: 0,
        kept: Vec::new(),
    };
    let mut run = first.set_off(0, None, Record::default()).expect("the rule");
    assert!(matches!(
        run.go(None, &mut desk, &Ahead(0)),
        Needs::Wait { .. }
    ));
    let record = run.written().expect("written");
    // The same text takes it, and so does one whose lines after the step changed.
    assert!(first.resume(&record).is_ok());
    let after = loaded(&source.replace("note f\"{n} {x}\"", "note \"changed\""));
    assert!(after.resume(&record).is_ok());
    let refused = |changed: &str| {
        let other = loaded(changed);
        other
            .resume(&record)
            .err()
            .unwrap_or_else(|| panic!("{changed}"))
            .to_string()
    };
    // The step stands on another line, or is another step.
    assert_eq!(
        refused(&source.replace("  let n = 1\n", "  let n = 1\n\n")),
        "the text has no `wait` at line 4, column 5 any more"
    );
    assert_eq!(
        refused(&source.replace("    wait 1s\n", "    note \"x\"\n")),
        "the text has no `wait` at line 4, column 5 any more"
    );
    // The rule stands elsewhere.
    assert_eq!(
        refused(&format!("let before = 1\n{source}")),
        "the text has no rule at line 1, column 1 any more"
    );
    // A name of the run is given no more.
    assert_eq!(
        refused(
            &source
                .replace("let n = 1", "let m = 1")
                .replace("{n}", "{m}")
        ),
        "the text gives no name `n` at line 2, column 7 any more"
    );
    // The `for` around the step is one no more.
    assert_eq!(
        refused(&source.replace("  for x in [1, 2] {", "  if true { let x = 1")),
        "more is open in a use than stands around its step"
    );
}

/// Answers what a run waits for that was made again, whatever it was made of.
fn goes_on(made: &mut Run, desk: &mut Desk) {
    let (id, reply) = match made.waits() {
        Some(Waiting::Time { id, .. } | Waiting::Until { id, .. }) => (id, Reply::Go),
        Some(Waiting::Call { id, .. }) => (id, Reply::Gave(Value::text("an answer"))),
        None => return,
    };
    let _ = made.go(Some((id, reply)), desk, &Ahead(0));
}

#[test]
fn what_is_not_what_was_written_is_refused_and_ends_nothing() {
    what_is_not_what_was_written(false);
}

#[test]
fn what_is_not_what_was_written_at_a_call_is_refused_and_ends_nothing() {
    what_is_not_what_was_written(true);
}

/// The run is written between two tries of a call, or where it awaits the answer to it.
fn what_is_not_what_was_written(at_the_call: bool) {
    let source = "on tick {\n  for x in [1, 2, 3] {\n    flaky \"1 a\" retry 2 wait 1s\n  }\n}\n";
    let loaded = loaded(source);
    let mut desk = Desk {
        ticks: 0,
        kept: Vec::new(),
    };
    let mut run = loaded
        .set_off(0, None, Record::default())
        .expect("the rule");
    let Needs::Call { id, .. } = run.go(None, &mut desk, &Ahead(0)) else {
        panic!("a call");
    };
    if !at_the_call {
        let failed = Reply::Failed(Failure::new(FailureCode::Failed, "no"));
        assert!(matches!(
            run.go(Some((id, failed)), &mut desk, &Ahead(0)),
            Needs::Wait { .. }
        ));
    }
    let record = run.written().expect("written");
    assert!(loaded.resume(&record).is_ok());
    // Each field of the record, and of each record in it, is given other values in
    // turn: what comes of it is a run, or a few words, and never a panic.
    let others = [
        Value::None,
        Value::Int(-1),
        Value::Int(i64::MAX),
        Value::text("for"),
        Value::list(vec![Value::Int(1)]),
        Value::list(Vec::new()),
        Value::Record(Record::default()),
    ];
    let mut tried = 0;
    let mut paths: Vec<Vec<String>> = vec![Vec::new()];
    while let Some(path) = paths.pop() {
        // The value at the path, and the paths of what it holds.
        fn at<'v>(value: &'v Value, path: &[String]) -> &'v Value {
            match (value, path.split_first()) {
                (_, None) => value,
                (Value::Record(record), Some((name, rest))) => {
                    at(record.get_str(name).expect("a field"), rest)
                }
                (Value::List(_), Some(_)) => panic!("a list is gone into by its first element"),
                _ => panic!("no such path"),
            }
        }
        fn put(value: &mut Value, path: &[String], new: &Value) {
            match (value, path.split_first()) {
                (value, None) => *value = new.clone(),
                (Value::Record(record), Some((name, rest))) => {
                    put(
                        record.change(&name.as_str().into()).expect("a field"),
                        rest,
                        new,
                    );
                }
                _ => panic!("no such path"),
            }
        }
        let whole = Value::Record(record.clone());
        if let Value::Record(inner) = at(&whole, &path) {
            for (name, value) in inner.iter() {
                let mut deeper = path.clone();
                deeper.push(name.as_str().to_owned());
                // A list of records is tried as a whole, and its first record inside.
                if matches!(value, Value::Record(_)) {
                    paths.push(deeper.clone());
                }
                for other in &others {
                    let mut changed = whole.clone();
                    put(&mut changed, &deeper, other);
                    let Value::Record(changed) = changed else {
                        continue;
                    };
                    if let Ok(mut made) = loaded.resume(&changed) {
                        // What is taken goes on to an end.
                        goes_on(&mut made, &mut desk);
                    }
                    tried += 1;
                }
            }
        }
    }
    assert!(tried > 30, "{tried}");
    // The uses, and what is open in the first of them, are changed too.
    let Some(Value::List(uses)) = record.get_str("uses") else {
        panic!("the uses");
    };
    let Some(Value::Record(first)) = uses.get(0) else {
        panic!("a use");
    };
    for name in ["file", "action", "names", "open"] {
        for other in &others {
            let mut of = first.clone();
            of.set(name.into(), other.clone());
            let mut changed = record.clone();
            changed.set("uses".into(), Value::list(vec![Value::Record(of)]));
            let _ = loaded.resume(&changed);
        }
    }
    let Some(Value::List(open)) = first.get_str("open") else {
        panic!("what is open");
    };
    for at in 0..open.len() {
        let Some(Value::Record(entry)) = open.get(at) else {
            panic!("an entry");
        };
        let names: Vec<String> = entry
            .iter()
            .map(|(name, _)| name.as_str().to_owned())
            .collect();
        for name in &names {
            for other in &others {
                let mut entry = entry.clone();
                entry.set(name.as_str().into(), other.clone());
                let mut entries: Vec<Value> =
                    (0..open.len()).filter_map(|at| open.get(at)).collect();
                entries[at] = Value::Record(entry);
                let mut of = first.clone();
                of.set("open".into(), Value::list(entries));
                let mut changed = record.clone();
                changed.set("uses".into(), Value::list(vec![Value::Record(of)]));
                if let Ok(mut made) = loaded.resume(&changed) {
                    goes_on(&mut made, &mut desk);
                }
            }
        }
    }
}

#[test]
fn a_host_that_cannot_keep_a_run_fails_its_wait() {
    let source = "on tick {\n  defer { note \"tidy\" }\n  wait 1s\n  note \"after\"\n}\n";
    let loaded = loaded(source);
    let mut desk = Desk {
        ticks: 0,
        kept: Vec::new(),
    };
    let mut run = loaded
        .set_off(0, None, Record::default())
        .expect("the rule");
    let Needs::Wait { id, .. } = run.go(None, &mut desk, &Ahead(0)) else {
        panic!("a wait");
    };
    let limit = Failure::new(FailureCode::Limit, "the place keeps no more for this file");
    let Needs::Call { id, action, .. } =
        run.go(Some((id, Reply::Failed(limit))), &mut desk, &Ahead(0))
    else {
        panic!("the deferred step");
    };
    assert_eq!(&*action, "note");
    let Needs::Failed(failure) = run.go(Some((id, Reply::Gave(Value::None))), &mut desk, &Ahead(0))
    else {
        panic!("a failure");
    };
    assert_eq!(
        failure.to_string(),
        "limit: the place keeps no more for this file"
    );
}

/// A run holds the files that it is a run of. It goes on after the file that began
/// it was let go, as where a host has read another text in its place, and does the
/// steps of the text that it was begun with.
#[test]
fn a_run_goes_on_after_its_file_is_let_go() {
    let source = "on tick {\n  note \"one\"\n  wait 1s\n  note f\"two {ticks}\"\n}\n";
    let (kept, ..) = played(&loaded(source), false, 0);
    let first = loaded(source);
    let mut run = first.set_off(0, None, Record::default()).expect("the rule");
    drop(first);
    let _other = loaded("on tick {\n  note \"other\"\n}\n");
    let mut desk = Desk {
        ticks: 0,
        kept: Vec::new(),
    };
    let mut lines = Vec::new();
    let mut answer = None;
    loop {
        let (id, reply) = match run.go(answer.take(), &mut desk, &Ahead(0)) {
            Needs::Call {
                id, action, args, ..
            } => {
                let text = match args.get_str("text") {
                    Some(Value::Text(text)) => text.as_str().to_owned(),
                    _ => String::new(),
                };
                lines.push(format!("{action} {text}"));
                (id, Reply::Gave(Value::None))
            }
            Needs::Wait { id, time, .. } => {
                // What is written down of it names the rule by where it stands.
                assert_eq!(run.rule(), Some(0));
                assert!(run.written().is_some(), "a run that waits is written");
                lines.push(format!("wait {}", time.0));
                desk.ticks += 1;
                (id, Reply::Go)
            }
            Needs::Done(value) => {
                lines.push(format!("done {}", written(&value)));
                break;
            }
            other => panic!("the run asked for {other:?}"),
        };
        answer = Some((id, reply));
    }
    assert_eq!(lines, kept);
    assert_eq!(lines[0], "note one");
    assert_eq!(lines[2], "note two 1");
}

/// Plays a run to its end with a host that gives nothing: its calls, each as the
/// text of its `note`, and how it ended. At a call whose text begins with `use `,
/// `inside` is asked for what the call gives, with the run that waits for it.
fn calls_of(
    run: &mut Run,
    inside: &mut dyn FnMut(&str, &mut Run) -> Reply,
) -> (Vec<String>, String) {
    let mut desk = Desk {
        ticks: 0,
        kept: Vec::new(),
    };
    let mut lines = Vec::new();
    let mut answer = None;
    loop {
        let (id, reply) = match run.go(answer.take(), &mut desk, &Ahead(0)) {
            Needs::Call { id, args, .. } => {
                let text = match args.get_str("text") {
                    Some(Value::Text(text)) => text.as_str().to_owned(),
                    _ => String::new(),
                };
                let reply = if text.starts_with("use ") {
                    inside(&text, run)
                } else {
                    Reply::Gave(Value::None)
                };
                lines.push(text);
                (id, reply)
            }
            Needs::Wait { id, .. } => (id, Reply::Go),
            Needs::Done(_) => return (lines, "done".to_owned()),
            Needs::Failed(failure) => {
                return (lines, failure.to_string());
            }
            other => panic!("the run asked for {other:?}"),
        };
        answer = Some((id, reply));
    }
}

/// A host that does a call of a run as a run of its own, of another rule here: the
/// run inside counts on from what the run that asked had counted, and that one
/// from what the run inside counted. `handed` says whether the host does so.
fn nested(source: &str, calls: u32, handed: bool) -> (Vec<String>, String, Vec<String>, String) {
    let loaded = loaded_at(source, calls);
    let mut outer = loaded
        .set_off(0, None, Record::default())
        .expect("the rule");
    let mut within = (Vec::new(), String::new());
    let mut inside = |_: &str, asked: &mut Run| {
        let mut inner = loaded
            .set_off(1, None, Record::default())
            .expect("the rule");
        if handed {
            inner.counts_on(asked.counted());
        }
        within = calls_of(&mut inner, &mut |_, _| Reply::Gave(Value::None));
        if handed {
            asked.counts_on(inner.counted());
        }
        // A host that hands the counts on gives the limit with them, and no failure.
        match within.1.split_once(": ") {
            Some(("limit", message)) if !handed => {
                Reply::Failed(Failure::new(FailureCode::Limit, message))
            }
            _ => Reply::Gave(Value::None),
        }
    };
    let (lines, ended) = calls_of(&mut outer, &mut inside);
    (lines, ended, within.0, within.1)
}

/// A loop with a use that brings a limit fails with it there, and asks for nothing more.
#[test]
fn a_loop_that_waits_for_its_host_is_told_of_a_limit() {
    let source = "on tick {\n  for text in [\"use it\", \"b\"] { note text }\n}\n\
        on tick {\n  note \"x\"\n  note \"y\"\n  note \"z\"\n}\n";
    let (lines, ended, inner, inner_ended) = nested(source, 5, true);
    assert_eq!(
        (
            lines.len(),
            ended.as_str(),
            inner.len(),
            inner_ended.as_str()
        ),
        (2, "done", 3, "done")
    );
    let (lines, ended, inner, inner_ended) = nested(source, 3, true);
    assert_eq!((lines.len(), inner.len()), (1, 2));
    assert_eq!(inner_ended, "limit: the run passed the limit of 3 calls");
    assert_eq!(ended, "limit: the run has reached a limit of its place");
}

/// The runs of one use have the calls of the place together.
#[test]
fn a_run_counts_on_from_the_calls_of_another() {
    let source = "on tick {\n  note \"use it\"\n  note \"a\"\n  note \"b\"\n  note \"c\"\n}\n\
        on tick {\n  note \"x\"\n  note \"y\"\n  note \"z\"\n}\n";
    // Each run by itself has the five calls of the place.
    let (lines, ended, inner, inner_ended) = nested(source, 5, false);
    assert_eq!(lines, ["use it", "a", "b", "c"]);
    assert_eq!((ended.as_str(), inner_ended.as_str()), ("done", "done"));
    assert_eq!(inner, ["x", "y", "z"]);
    // Together, the one that asked has one call left after the three of the other.
    let (lines, ended, inner, inner_ended) = nested(source, 5, true);
    assert_eq!(inner, ["x", "y", "z"]);
    assert_eq!(inner_ended, "done");
    assert_eq!(lines, ["use it", "a"]);
    assert_eq!(ended, "limit: the run passed the limit of 5 calls");
}

/// A run that counts on from one that reached a limit fails with it, whatever it
/// is answered, and its deferred steps have what is left of the tenth.
#[test]
fn a_limit_of_one_run_is_the_limit_of_the_run_that_asked() {
    let source = "on tick {\n  defer { note \"tidy\" }\n  note \"use it\"\n  note \"never\"\n}\n\
        on tick {\n  defer { note \"inner tidy\" }\n  note \"x\"\n  note \"y\"\n  note \"z\"\n}\n";
    let (lines, ended, inner, inner_ended) = nested(source, 3, true);
    // The run inside has two calls after the call that began it, and its deferred
    // step one: the tenth of three calls.
    assert_eq!(inner, ["x", "y", "inner tidy"]);
    assert_eq!(inner_ended, "limit: the run passed the limit of 3 calls");
    // That one was the tenth, so the deferred step of the run that asked has none.
    assert_eq!(lines, ["use it"]);
    assert!(ended.starts_with("limit: "), "{ended}");
}

/// A run that begins after a limit does deferred steps: it does not fail where it
/// begins, and has the tenth.
#[test]
fn a_run_that_begins_after_a_limit_has_the_tenth() {
    // Twenty calls, so the tenth is two.
    let source = "on tick {\n  defer { note \"use it\" }\n  for n in [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21] {\n    note \"n\"\n  }\n}\n\
        on tick {\n  note \"x\"\n  note \"y\"\n  note \"z\"\n}\n";
    let (lines, ended, inner, inner_ended) = nested(source, 20, true);
    assert_eq!(lines.len(), 21, "{lines:?}");
    assert_eq!(lines[20], "use it");
    assert_eq!(ended, "limit: the run passed the limit of 20 calls");
    // The deferred step took one of the two, and the run inside has the other.
    assert_eq!(inner, ["x"]);
    assert_eq!(inner_ended, "limit: the run passed the limit of 20 calls");
}

/// The runs of one use have the units of the place together, and have them anew
/// once one of them has waited.
#[test]
fn a_run_counts_on_from_the_units_of_another() {
    let spin = "  for x in range(15) {\n    let a = [y for y in range(2000)]\n  }\n";
    let source = |waits: &str| {
        format!(
            "on tick {{\n  note \"use it\"\n{spin}  note \"after\"\n}}\non tick {{\n{spin}{waits}}}\n"
        )
    };
    // Each run by itself is within the units of the place.
    let (lines, ended, _, inner_ended) = nested(&source(""), 100, false);
    assert_eq!(lines, ["use it", "after"]);
    assert_eq!((ended.as_str(), inner_ended.as_str()), ("done", "done"));
    // Together they are not.
    let (lines, ended, _, inner_ended) = nested(&source(""), 100, true);
    assert_eq!(inner_ended, "done");
    assert_eq!(lines, ["use it"]);
    assert_eq!(ended, "limit: the work passed the limit of 100000 units");
    // The run inside waits when it has computed: the units are anew for both.
    let (lines, ended, _, inner_ended) = nested(&source("  wait 1s\n"), 100, true);
    assert_eq!(lines, ["use it", "after"]);
    assert_eq!((ended.as_str(), inner_ended.as_str()), ("done", "done"));
}

fn desk() -> Desk {
    Desk {
        ticks: 0,
        kept: Vec::new(),
    }
}

/// The text of a call of `note`.
fn text_of(args: &Record) -> String {
    match args.get_str("text") {
        Some(Value::Text(text)) => text.as_str().to_owned(),
        _ => String::new(),
    }
}

/// A run that begins after a limit has the tenth of the units as well, and does
/// not have it anew after a wait.
#[test]
fn a_run_that_begins_after_a_limit_has_the_tenth_of_the_units() {
    let spin = |turns: u32| {
        format!("  for x in range({turns}) {{\n    let a = [y for y in range(2000)]\n  }}\n")
    };
    let source = |inside: &str| {
        format!(
            "on tick {{\n  defer {{ note \"use it\" }}\n{}}}\non tick {{\n{inside}  note \"x\"\n}}\n",
            spin(30)
        )
    };
    // One turn of the spin is some 4,000 units: within the tenth, which is 10,000.
    let (lines, ended, inner, inner_ended) = nested(&source(&spin(1)), 100, true);
    assert_eq!(lines, ["use it"]);
    assert_eq!(ended, "limit: the work passed the limit of 100000 units");
    assert_eq!(inner, ["x"]);
    assert_eq!(inner_ended, "done");
    // Three turns are not.
    let (.., inner, inner_ended) = nested(&source(&spin(3)), 100, true);
    assert!(inner.is_empty(), "{inner:?}");
    assert_eq!(
        inner_ended,
        "limit: the work passed the limit of 10000 units"
    );
    // Nor are three with a wait among them.
    let waits = format!("{}  wait 1s\n{}{}", spin(1), spin(1), spin(1));
    let (.., inner, inner_ended) = nested(&source(&waits), 100, true);
    assert!(inner.is_empty(), "{inner:?}");
    assert_eq!(
        inner_ended,
        "limit: the work passed the limit of 10000 units"
    );
}

/// Once the deferred steps of a use have spent their tenth, in whichever run, those
/// that are left are not done: also one that only computes.
#[test]
fn the_deferred_steps_that_are_left_are_not_done_in_any_run() {
    // Twenty calls, so the tenth is two: the deferred call takes one, and the run
    // inside has the other.
    let source = "keep seen = 0\non tick {\n  defer { set seen = 1 }\n  defer { note \"use it\" }\n  for n in [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21] {\n    note \"n\"\n  }\n}\n\
        on tick {\n  note \"x\"\n  note \"y\"\n}\n";
    let plays = |handed: bool| {
        let loaded = loaded_at(source, 20);
        let mut desk = desk();
        let mut outer = loaded
            .set_off(0, None, Record::default())
            .expect("the rule");
        let mut answer = None;
        loop {
            match outer.go(answer.take(), &mut desk, &Ahead(0)) {
                Needs::Call { id, args, .. } => {
                    if text_of(&args) == "use it" {
                        let mut inner = loaded
                            .set_off(1, None, Record::default())
                            .expect("the rule");
                        if handed {
                            inner.counts_on(outer.counted());
                        }
                        let (lines, _) = calls_of(&mut inner, &mut |_, _| Reply::Gave(Value::None));
                        assert_eq!(lines.len(), if handed { 1 } else { 2 }, "{lines:?}");
                        if handed {
                            outer.counts_on(inner.counted());
                        }
                    }
                    answer = Some((id, Reply::Gave(Value::None)));
                }
                Needs::Failed(failure) => {
                    assert_eq!(failure.message, "the run passed the limit of 20 calls");
                    break;
                }
                other => panic!("the run asked for {other:?}"),
            }
        }
        let kept = desk.kept.iter();
        kept.map(|(name, value)| format!("{name} = {}", written(value)))
            .collect::<Vec<_>>()
    };
    assert_eq!(plays(false), ["seen = 1"]);
    assert!(plays(true).is_empty());
}

/// A limit that was reached stays reached: a run that is past one takes no counts
/// from before it.
#[test]
fn a_limit_that_was_reached_is_not_taken_back() {
    // Twenty calls, so the tenth is two.
    let source = "on tick {\n  defer {\n    for n in [1, 2, 3, 4, 5] {\n      note \"use tidy\"\n    }\n  }\n  for n in [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21] {\n    note \"n\"\n  }\n}\n\
        on tick {\n  note \"x\"\n}\n";
    let loaded = loaded_at(source, 20);
    let mut run = loaded
        .set_off(0, None, Record::default())
        .expect("the rule");
    let fresh = loaded
        .set_off(1, None, Record::default())
        .expect("the rule");
    // At each deferred call a host tells the run of a run that has counted nothing.
    let (lines, ended) = calls_of(&mut run, &mut |_, asked| {
        asked.counts_on(fresh.counted());
        Reply::Gave(Value::None)
    });
    assert_eq!(lines.len(), 22, "{lines:?}");
    assert_eq!(lines[21], "use tidy");
    assert_eq!(ended, "limit: the run passed the limit of 20 calls");
}

/// A run may be told of the counts of one whose place gives more calls: it then has more
/// left than its own place gives, and has used none.
#[test]
fn a_run_that_was_handed_more_calls_than_its_place_gives_has_used_none() {
    let source = "on tick every 1s when ticks < 9 {\n  note \"n\"\n}\n";
    let (few, many) = (loaded_at(source, 3), loaded_at(source, 20));
    let begun = |loaded: &Loaded| (loaded.set_off(0, None, Record::default())).expect("the rule");
    let mut run = begun(&few);
    run.counts_on(begun(&many).counted());
    assert_eq!(run.spent().calls, 0);
    let mut desk = desk();
    let mut answer = None;
    // Its steps are done twice, and it has the calls of its own place for the second time.
    for _ in 0..3 {
        match run.go(answer.take(), &mut desk, &Ahead(0)) {
            Needs::Call { id, .. } => answer = Some((id, Reply::Gave(Value::None))),
            Needs::Wait { id, .. } => answer = Some((id, Reply::Go)),
            other => panic!("the run asked for {other:?}"),
        }
    }
    assert_eq!(run.spent().calls, 1);
}

/// A run that is told of a limit, and answered with the failure of the run that
/// reached it, fails with that failure: it says where the limit was reached.
#[test]
fn a_run_fails_with_the_limit_that_it_is_answered_with() {
    let source = "on tick {\n  defer { note \"tidy\" }\n  note \"use it\" else { note \"never\" }\n  note \"never\"\n}\n\
        on tick {\n  note \"x\"\n  note \"y\"\n  note \"z\"\n}\n";
    let loaded = loaded_at(source, 3);
    let mut desk = desk();
    let mut outer = loaded
        .set_off(0, None, Record::default())
        .expect("the rule");
    let Needs::Call { id, .. } = outer.go(None, &mut desk, &Ahead(0)) else {
        panic!("the run asks for its call");
    };
    let mut inner = loaded
        .set_off(1, None, Record::default())
        .expect("the rule");
    inner.counts_on(outer.counted());
    let mut answer = None;
    let failure = loop {
        match inner.go(answer.take(), &mut desk, &Ahead(0)) {
            Needs::Call { id, .. } => answer = Some((id, Reply::Gave(Value::None))),
            Needs::Failed(failure) => break failure,
            other => panic!("the run asked for {other:?}"),
        }
    };
    assert_eq!(failure.at.as_ref().map(|at| at.line), Some(9));
    outer.counts_on(inner.counted());
    // The deferred step of the run that asked has the tenth, which is one call.
    let answer = Some((id, Reply::Failed(failure)));
    let Needs::Call { id, args, .. } = outer.go(answer, &mut desk, &Ahead(0)) else {
        panic!("the run asks for its deferred call");
    };
    assert_eq!(text_of(&args), "tidy");
    let answer = Some((id, Reply::Gave(Value::None)));
    let Needs::Failed(failure) = outer.go(answer, &mut desk, &Ahead(0)) else {
        panic!("the run fails");
    };
    assert_eq!(failure.message, "the run passed the limit of 3 calls");
    assert_eq!(failure.at.as_ref().map(|at| at.line), Some(9));
    // Another failure that it is answered with is given up, as any answer is.
    let mut outer = loaded
        .set_off(0, None, Record::default())
        .expect("the rule");
    let Needs::Call { id, .. } = outer.go(None, &mut desk, &Ahead(0)) else {
        panic!("the run asks for its call");
    };
    outer.counts_on(inner.counted());
    let other = Failure::new(FailureCode::Failed, "it broke");
    let needs = outer.go(Some((id, Reply::Failed(other))), &mut desk, &Ahead(0));
    let lines = played_on(&mut outer, &mut desk, needs);
    assert_eq!(
        lines,
        ["tidy", "limit: the run has reached a limit of its place"]
    );
}

/// A run that is told of the limit of another and answered with another failure
/// fails with the limit all the same, at its step: the answer is given up, as
/// any is. Its deferred steps are done whole, within the tenth.
#[test]
fn a_run_that_is_told_of_a_limit_fails_where_it_stands() {
    let source = "on tick {\n  defer {\n    note \"tidy\"\n    note \"tidy more\"\n  }\n  note \"use it\"\n  note \"never\"\n}\n\
        on tick {\n  for x in range(30) {\n    note \"x\"\n  }\n}\n";
    let loaded = loaded_at(source, 20);
    let mut desk = desk();
    let mut outer = loaded
        .set_off(0, None, Record::default())
        .expect("the rule");
    let Needs::Call { id, .. } = outer.go(None, &mut desk, &Ahead(0)) else {
        panic!("the run asks for its call");
    };
    let mut inner = loaded
        .set_off(1, None, Record::default())
        .expect("the rule");
    inner.counts_on(outer.counted());
    let (_, ended) = calls_of(&mut inner, &mut |_, _| Reply::Gave(Value::None));
    assert_eq!(ended, "limit: the run passed the limit of 20 calls");
    outer.counts_on(inner.counted());
    let other = Failure::new(FailureCode::Failed, "it broke");
    let mut needs = outer.go(Some((id, Reply::Failed(other))), &mut desk, &Ahead(0));
    let mut lines = Vec::new();
    let failure = loop {
        needs = match needs {
            Needs::Call { id, args, .. } => {
                lines.push(text_of(&args));
                outer.go(Some((id, Reply::Gave(Value::None))), &mut desk, &Ahead(0))
            }
            Needs::Failed(failure) => break failure,
            other => panic!("the run asked for {other:?}"),
        };
    };
    assert_eq!(lines, ["tidy", "tidy more"]);
    assert_eq!(failure.code, FailureCode::Limit);
    assert_eq!(failure.message, "the run has reached a limit of its place");
    assert_eq!(failure.at.as_ref().map(|at| at.line), Some(6));
}

/// A place at which the uses of a call go on side by side.
fn side_by_side(source: &str, calls: u32) -> Loaded {
    let place = format!(
        "{{\"place\": \"rules\", \"level\": 3, \"packs\": [\"desk\"], \"keeps\": true, \"units\": 100000, \"calls\": {calls}, \"parallel\": 4}}"
    );
    let packs = vec![Pack::from_json(DESK).expect("the pack")];
    let host = Host::new(Place::from_json(&place).expect("the place"), packs).expect("the host");
    load("rules.cotl", source, &host, &mut NoFiles)
        .unwrap_or_else(|findings| panic!("{source}\n{findings:#?}"))
}

/// Goes on with a run whose uses go on side by side until each of them waits: the
/// calls that are out, by their numbers and their texts.
fn calls_out(run: &mut Run, desk: &mut Desk) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    loop {
        match run.go(None, desk, &Ahead(0)) {
            Needs::Call { id, args, .. } => out.push((id, text_of(&args))),
            Needs::Answers => return out,
            other => panic!("the run asked for {other:?}"),
        }
    }
}

/// Plays a run on from what it needs, with every call answered at once: its calls,
/// and how it ended.
fn played_on(run: &mut Run, desk: &mut Desk, mut needs: Needs) -> Vec<String> {
    let mut lines = Vec::new();
    loop {
        needs = match needs {
            Needs::Call { id, args, .. } => {
                lines.push(text_of(&args));
                run.go(Some((id, Reply::Gave(Value::None))), desk, &Ahead(0))
            }
            Needs::Failed(failure) => {
                lines.push(failure.to_string());
                return lines;
            }
            other => panic!("the run asked for {other:?}"),
        };
    }
}

/// A host ends a run whose uses go on side by side with the failure of what one of
/// them awaited: it is the failure of that use, and of the call.
#[test]
fn a_run_with_uses_side_by_side_is_ended_with_a_failure() {
    let broke = || Failure::new(FailureCode::Failed, "the second broke");
    // The uses ask the host themselves.
    let asked = "on tick {\n  defer { note \"tidy\" }\n  note f\"use {x}\" each x in [1, 2] concurrent 2 else { note \"never\" }\n  note \"never\"\n}\n";
    let loaded = side_by_side(asked, 100);
    let mut desk = desk();
    let mut run = loaded
        .set_off(0, None, Record::default())
        .expect("the rule");
    let out = calls_out(&mut run, &mut desk);
    assert_eq!(out.len(), 2, "{out:?}");
    let needs = run.end_failed(out[1].0, broke(), &mut desk, &Ahead(0));
    let lines = played_on(&mut run, &mut desk, needs);
    assert_eq!(lines, ["tidy", "failed: the second broke"]);
    // So it is with a number that no use awaited.
    let mut run = loaded
        .set_off(0, None, Record::default())
        .expect("the rule");
    let out = calls_out(&mut run, &mut desk);
    let needs = run.end_failed(out[1].0 + 7, broke(), &mut desk, &Ahead(0));
    let lines = played_on(&mut run, &mut desk, needs);
    assert_eq!(lines, ["tidy", "failed: the second broke"]);
    // Each use is an action of the file, with deferred steps of its own.
    let strands = "action _helps(x: int) {\n  defer { note f\"tidy {x}\" }\n  note f\"use {x}\" else { note \"never\" }\n  note \"never\"\n}\n\
        on tick {\n  _helps x each x in [1, 2] concurrent 2\n  note \"never\"\n}\n";
    let loaded = side_by_side(strands, 100);
    let mut run = loaded
        .set_off(0, None, Record::default())
        .expect("the rule");
    let out = calls_out(&mut run, &mut desk);
    assert_eq!(out.len(), 2, "{out:?}");
    let needs = run.end_failed(out[1].0, broke(), &mut desk, &Ahead(0));
    let mut lines = played_on(&mut run, &mut desk, needs);
    let ended = lines.pop();
    lines.sort();
    assert_eq!(lines, ["tidy 1", "tidy 2"]);
    assert_eq!(ended.as_deref(), Some("failed: the second broke"));
    // The failure is that of the use that awaited the call, the first here: a
    // deferred step of a later use that fails does not stand before it.
    let mut run = loaded
        .set_off(0, None, Record::default())
        .expect("the rule");
    let out = calls_out(&mut run, &mut desk);
    let mut needs = run.end_failed(out[0].0, broke(), &mut desk, &Ahead(0));
    let failure = loop {
        needs = match needs {
            Needs::Call { id, args, .. } => {
                let reply = match text_of(&args).as_str() {
                    "tidy 2" => {
                        Reply::Failed(Failure::new(FailureCode::Failed, "the tidying broke"))
                    }
                    _ => Reply::Gave(Value::None),
                };
                run.go(Some((id, reply)), &mut desk, &Ahead(0))
            }
            Needs::Failed(failure) => break failure,
            other => panic!("the run asked for {other:?}"),
        };
    };
    assert_eq!(failure.message, "the second broke");
}

/// A use that goes on beside others and is answered with the limit that another
/// run reached fails with that limit, which stands before the failure of the
/// uses that only met it.
#[test]
fn a_use_beside_others_fails_with_the_limit_that_it_is_answered_with() {
    let source = "action _helps(x: int) {\n  note f\"use {x}\"\n}\n\
        on tick {\n  _helps x each x in [1, 2] concurrent 2\n  note \"never\"\n}\n\
        on tick {\n  note \"x\"\n  note \"y\"\n}\n";
    // Three calls: the two of the uses, and one of the run that does the first.
    let loaded = side_by_side(source, 3);
    let mut desk = desk();
    let mut run = loaded
        .set_off(0, None, Record::default())
        .expect("the rule");
    let out = calls_out(&mut run, &mut desk);
    assert_eq!(out.len(), 2, "{out:?}");
    let mut inner = loaded
        .set_off(1, None, Record::default())
        .expect("the rule");
    inner.counts_on(run.counted());
    let mut answer = None;
    let limit = loop {
        match inner.go(answer.take(), &mut desk, &Ahead(0)) {
            Needs::Call { id, .. } => answer = Some((id, Reply::Gave(Value::None))),
            Needs::Failed(failure) => break failure,
            other => panic!("the run asked for {other:?}"),
        }
    };
    assert_eq!(limit.at.as_ref().map(|at| at.line), Some(10));
    run.counts_on(inner.counted());
    let mut needs = run.go(Some((out[0].0, Reply::Failed(limit))), &mut desk, &Ahead(0));
    if matches!(needs, Needs::Answers) {
        let answer = Some((out[1].0, Reply::Gave(Value::None)));
        needs = run.go(answer, &mut desk, &Ahead(0));
    }
    let Needs::Failed(failure) = needs else {
        panic!("the run asked for {needs:?}");
    };
    assert_eq!(failure.message, "the run passed the limit of 3 calls");
    assert_eq!(failure.at.as_ref().map(|at| at.line), Some(10));
}

/// A host ends a run with the failure of what the run awaited: the run leaves its
/// blocks as failed with it, and no `else` takes it. A run that had failed before
/// ends with its own failure, the first, but a `limit` stands before any other.
#[test]
fn a_run_is_ended_with_the_failure_of_what_it_awaited() {
    let ended_with = |source: &str, code: FailureCode, message: &str| {
        let loaded = loaded(source);
        let mut desk = desk();
        let mut run = loaded
            .set_off(0, None, Record::default())
            .expect("the rule");
        let mut lines = Vec::new();
        let mut needs = run.go(None, &mut desk, &Ahead(0));
        loop {
            needs = match needs {
                Needs::Call { id, args, .. } => {
                    let text = text_of(&args);
                    let awaited = text == "use it";
                    lines.push(text);
                    if awaited {
                        let failure = Failure::new(code.clone(), message);
                        run.end_failed(id, failure, &mut desk, &Ahead(0))
                    } else {
                        let answer = Some((id, Reply::Gave(Value::None)));
                        run.go(answer, &mut desk, &Ahead(0))
                    }
                }
                Needs::Failed(failure) => {
                    lines.push(failure.to_string());
                    return lines;
                }
                other => panic!("the run asked for {other:?}"),
            };
        }
    };
    let awaits = "on tick {\n  defer { note \"tidy\" }\n  note \"use it\" else { note \"never\" }\n  note \"never\"\n}\n";
    assert_eq!(
        ended_with(awaits, FailureCode::Failed, "it broke"),
        ["use it", "tidy", "failed: it broke"]
    );
    // The run had failed, and the call is one of its deferred steps: the rest of
    // that `defer` is not done, and the others are.
    let had_failed = "on tick {\n  defer { note \"last\" }\n  defer {\n    note \"use it\"\n    note \"never\"\n  }\n  fail \"first\"\n}\n";
    assert_eq!(
        ended_with(had_failed, FailureCode::Failed, "second"),
        ["use it", "last", "failed: first"]
    );
    assert_eq!(
        ended_with(had_failed, FailureCode::Limit, "the limit of another run"),
        ["use it", "last", "limit: the limit of another run"]
    );
}

/// A run that counts on from another looks at the word of its host as before.
#[test]
fn a_run_that_counts_on_looks_at_the_word_of_its_host() {
    static WORD: AtomicBool = AtomicBool::new(false);
    let source = "on tick {\n  note \"use it\"\n  let n = 0\n  while n < 3000000 { set n += 1 }\n  note \"never\"\n}\n\
        on tick {\n  note \"x\"\n}\n";
    // More units than a look is apart from the next, several times over.
    let host = host_with(100_000_000, 100);
    let loaded = load("rules.cotl", source, &host, &mut NoFiles).expect("the file");
    let mut desk = desk();
    let mut run = loaded
        .set_off(0, None, Record::default())
        .expect("the rule");
    run.stop_at(&WORD);
    let Needs::Call { id, .. } = run.go(None, &mut desk, &Ahead(0)) else {
        panic!("the run asks for its call");
    };
    let inner = loaded
        .set_off(1, None, Record::default())
        .expect("the rule");
    run.counts_on(inner.counted());
    WORD.store(true, Ordering::Relaxed);
    let answer = Some((id, Reply::Gave(Value::None)));
    let Needs::Failed(failure) = run.go(answer, &mut desk, &Ahead(0)) else {
        panic!("the run fails");
    };
    // The word ended it, and neither the units of the place nor the end of its steps.
    assert_eq!(failure.message, "the host ended the run");
    assert!(run.is_stopped());
    assert!(run.units() < 3_000_000, "{}", run.units());
}

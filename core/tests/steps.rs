//! The steps of a file as a run does them: what it asks of its host and in which
//! order, how it ends, and what it counts.

#![expect(
    clippy::disallowed_types,
    reason = "the tables of a test's own host: the fuzzer runs none of them"
)]

#[path = "steps/storm.rs"]
mod storm;

use std::collections::HashMap;

use cotl_core::tools::Work;
use cotl_core::tools::function_named;
use cotl_core::{
    Act, Ahead, Facts, Failure, FailureCode, Fallible, Files, Host, Level, Limits, Loaded, Nearest,
    Needs, Pack, Place, Record, Reply, Run, Spent, UseError, Used, Value, Waiting, action_heads,
    load, load_with,
};

/// A pack as a host with a desk would have it, for these tests and for the files
/// that are made from the grammar.
const DESK: &str = cotl_made::DESK;

struct NoFiles;

impl Files for NoFiles {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Err(format!("no file `{path}`").into())
    }
}

/// Files by their names, as a host with one folder has them.
struct Folder<'a>(&'a [(&'a str, &'a str)]);

impl Files for Folder<'_> {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        match self.0.iter().find(|(name, _)| *name == path) {
            Some((name, text)) => Ok(Used {
                name: (*name).to_owned(),
                text: (*text).to_owned(),
            }),
            None => Err(format!("no file `{path}`").into()),
        }
    }
}

/// A place of level 3 that mounts the desk, with the limits that are given.
fn place(limits: &str) -> Host {
    let place = format!("{{\"place\": \"run\", \"level\": 3, \"packs\": [\"desk\"]{limits}}}");
    let packs = vec![Pack::from_json(DESK).expect("the pack")];
    Host::new(Place::from_json(&place).expect("the place"), packs).expect("the host")
}

fn loaded(source: &str, limits: &str) -> Loaded {
    load("steps.cotl", source, &place(limits), &mut NoFiles)
        .unwrap_or_else(|findings| panic!("{source}\n{findings:#?}"))
}

/// The errors of a file that is not loaded, each as its line, its code and its
/// message.
fn refused(source: &str) -> Vec<String> {
    let Err(findings) = load("steps.cotl", source, &place(""), &mut NoFiles) else {
        return Vec::new();
    };
    let errors = findings.iter().filter(|found| found.level == Level::Error);
    errors
        .map(|found| {
            format!(
                "{} {} {}",
                found.start.line,
                found.code.as_str(),
                found.message
            )
        })
        .collect()
}

/// A value as JSON writes it.
fn written(value: &Value) -> String {
    let json = function_named("json.text").expect("the function");
    let mut work = Work::new(None, Limits::default());
    match json.call(std::slice::from_ref(value), None, &Ahead(0), &mut work) {
        Ok(Value::Text(text)) => text.as_str().to_owned(),
        other => panic!("{value:?} is not written: {other:?}"),
    }
}

/// The arguments of a use, each as `name=value`.
fn arguments(args: &Record) -> String {
    let each: Vec<String> = args
        .iter()
        .map(|(name, value)| format!("{}={}", name.as_str(), written(value)))
        .collect();
    each.join(" ")
}

/// A host that does the actions of the desk, and writes down what it is asked.
#[derive(Default)]
struct Desk {
    /// What the run asked, in order.
    asked: Vec<String>,
    /// The times that the host let pass.
    ticks: i64,
    /// How often `flaky` was used, by its key.
    tried: HashMap<String, i64>,
    /// The streams that are open, by their numbers: the name that the lines above
    /// give each, what is left of it, and whether it fails at its end.
    streams: HashMap<u32, (usize, Vec<Value>, bool)>,
    /// How many streams were opened.
    opened: usize,
    /// The streams whose end was made as an answer, by the number of what was asked:
    /// each is forgotten when the run is given that answer.
    ends: HashMap<u32, u32>,
    /// Which elements of a stream the host has at hand, and which actions it does at once:
    /// none of them, every one, or every second one and so on.
    at_hand: usize,
    /// Where each use of an action stands, and whether it is of a step that was put off.
    from: Vec<(u32, bool)>,
}

impl Facts for Desk {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        match name {
            "ticks" => Ok(Value::Int(self.ticks)),
            "folder" => Ok(Value::text("/src")),
            _ => Err(Failure::new(
                FailureCode::NotThere,
                format!("no fact `{name}`"),
            )),
        }
    }

    fn next_element(&mut self, stream: u32) -> Option<Reply> {
        if !self.has_at_hand() {
            return None;
        }
        let reply = self.gives_next(stream);
        if !matches!(reply, Reply::Gave(_)) {
            self.streams.remove(&stream);
        }
        Some(reply)
    }

    fn act(&mut self, act: &Act<'_>) -> Option<Fallible<Value>> {
        if !self.has_at_hand() {
            return None;
        }
        let args = act.args();
        for (name, value) in act.iter() {
            assert!(
                act.get(name).is_some_and(|given| given.equals(value)),
                "{name}"
            );
        }
        assert_eq!(act.iter().count(), args.len());
        assert!(act.get("nothing").is_none());
        self.came(act.action(), &args, act.at().line, act.is_deferred());
        match self.does(act.action(), &args) {
            Reply::Gave(value) => Some(Ok(value)),
            Reply::Failed(failure) => Some(Err(failure)),
            other => panic!("{other:?}"),
        }
    }
}

impl Desk {
    fn has_at_hand(&self) -> bool {
        self.at_hand > 0 && self.asked.len().is_multiple_of(self.at_hand)
    }

    /// A use of an action came.
    fn came(&mut self, action: &str, args: &Record, line: u32, deferred: bool) {
        self.asked.push(format!("{action} {}", arguments(args)));
        self.from.push((line, deferred));
    }

    /// The next element of a stream that is open, or its end.
    fn gives_next(&mut self, stream: u32) -> Reply {
        let Some((name, left, fails)) = self.streams.get_mut(&stream) else {
            panic!("no stream {stream} is open")
        };
        self.asked.push(format!("next s{name}"));
        match left.pop() {
            Some(element) => Reply::Gave(element),
            None if *fails => {
                Reply::Failed(Failure::new(FailureCode::named("broken_pipe"), "broken"))
            }
            None => Reply::Ended,
        }
    }

    /// Does an action of the desk.
    fn does(&mut self, action: &str, args: &Record) -> Reply {
        let text = |name: &str| match args.get_str(name) {
            Some(Value::Text(text)) => text.as_str().to_owned(),
            _ => String::new(),
        };
        match action {
            "say" => Reply::Gave(Value::None),
            "echo" => Reply::Gave(args.get_str("value").cloned().unwrap_or(Value::None)),
            // Fails as often as `times` says, and then gives a text.
            "flaky" => {
                let key = text("key");
                let times = match args.get_str("times") {
                    Some(Value::Int(times)) => *times,
                    _ => 0,
                };
                let tried = self.tried.entry(key.clone()).or_default();
                *tried += 1;
                if *tried <= times {
                    let busy = FailureCode::named("busy");
                    Reply::Failed(Failure::new(busy, format!("`{key}` is busy")))
                } else {
                    Reply::Gave(Value::text(format!("ok:{key}")))
                }
            }
            // Gives a text of so many bytes, or so many lists of 1,000 elements, or
            // fails with the text as what it gave.
            "big" => {
                let int = |name: &str| match args.get_str(name) {
                    Some(Value::Int(int)) => *int as usize,
                    _ => 0,
                };
                let given = match int("lists") {
                    0 => Value::text("x".repeat(int("bytes"))),
                    lists => Value::list(vec![Value::list(vec![Value::Int(0); 1000]); lists]),
                };
                if args.get_str("fails").is_some_and(Value::holds) {
                    let mut failure = Failure::new(FailureCode::named("too_big"), "big");
                    failure.result = given;
                    Reply::Failed(failure)
                } else {
                    Reply::Gave(given)
                }
            }
            // Fails with the code that it is given.
            "boom" => Reply::Failed(Failure::new(FailureCode::named(&text("code")), "boom")),
            other => Reply::Failed(Failure::new(
                FailureCode::NotThere,
                format!("no action `{other}`"),
            )),
        }
    }

    /// Answers what a run needs, or gives how it ended. A `wait until` whose limit is
    /// ten seconds or less is at its limit at once.
    fn answer(&mut self, needs: Needs) -> Result<(u32, Reply), Needs> {
        match needs {
            Needs::Call {
                id,
                action,
                args,
                at,
                deferred,
                ..
            } => {
                self.came(&action, &args, at.line, deferred);
                Ok((id, self.does(&action, &args)))
            }
            Needs::Wait { id, time, .. } => {
                self.asked.push(format!("wait {}ms", time.0 / 1000));
                self.ticks += 1;
                Ok((id, Reply::Go))
            }
            Needs::Until {
                id, limit, again, ..
            } => {
                let again = if again { " again" } else { "" };
                self.asked
                    .push(format!("until {}ms{again}", limit.0 / 1000));
                self.ticks += 1;
                let reply = if limit.0 <= 10_000_000 {
                    Reply::AtLimit
                } else {
                    Reply::Go
                };
                Ok((id, reply))
            }
            // `lines` gives three texts, `numbers(n)` the whole numbers up to n, and
            // `broken` one number and then a failure.
            Needs::Next {
                id, stream, opens, ..
            } => {
                if let Some((fact, args)) = opens {
                    self.opened += 1;
                    let args: Vec<String> = args.iter().map(written).collect();
                    let line = format!("open s{} {fact}({})", self.opened, args.join(", "));
                    self.asked.push(line);
                    let mut left: Vec<Value> = match (fact.as_str(), args.first()) {
                        ("lines", _) => ["a", "b", "c"].into_iter().map(Value::text).collect(),
                        ("numbers", Some(most)) => {
                            let most: i64 = most.parse().unwrap_or(0);
                            (1..=most).map(Value::Int).collect()
                        }
                        _ => vec![Value::Int(1)],
                    };
                    left.reverse();
                    self.streams
                        .insert(stream, (self.opened, left, fact == "broken"));
                }
                let reply = self.gives_next(stream);
                if !matches!(reply, Reply::Gave(_)) {
                    self.ends.insert(id, stream);
                }
                Ok((id, reply))
            }
            Needs::Close { id, stream, .. } => {
                let Some((name, ..)) = self.streams.remove(&stream) else {
                    panic!("no stream {stream} is open")
                };
                self.asked.push(format!("close s{name}"));
                Ok((id, Reply::Go))
            }
            ended => Err(ended),
        }
    }

    /// The run is given the answer with this number: a stream that it ends is over.
    fn gives(&mut self, id: u32) {
        if let Some(stream) = self.ends.remove(&id) {
            self.streams.remove(&stream);
        }
    }

    /// Goes on with a run to its end.
    fn goes_on(&mut self, run: &mut Run, first: Needs) -> String {
        let mut needs = first;
        loop {
            match self.answer(needs) {
                Ok(reply) => {
                    self.gives(reply.0);
                    needs = run.go(Some(reply), self, &Ahead(0));
                }
                Err(ended) => return how(&ended),
            }
        }
    }
}

/// How a run ended, in a line.
fn how(ended: &Needs) -> String {
    match ended {
        Needs::Done(value) => format!("done {}", written(value)),
        Needs::Failed(failure) => format!("failed {}: {}", failure.code.as_str(), failure.message),
        Needs::Stopped => "stopped".to_owned(),
        other => panic!("the run has not ended: {other:?}"),
    }
}

/// A record of arguments, from `name: value` as cotl writes a record.
fn record(fields: &[(&str, Value)]) -> Record {
    let mut record = Record::default();
    for (name, value) in fields {
        record.set((*name).into(), value.clone());
    }
    record
}

/// The arguments that an action is given, by their names.
type Given<'a> = &'a [(&'a str, Value)];

/// What a run of an action asked of its host, how it ended, and its units and calls.
struct Ran {
    asked: Vec<String>,
    from: Vec<(u32, bool)>,
    how: String,
    units: u64,
    calls: u64,
    spent: Spent,
}

/// Runs an action, with a host that is asked for each element of a stream. One that has them
/// at hand, all or some, sees the same: what is asked in which order, the end and the counts.
/// So does one that does actions at once, all or some.
#[track_caller]
fn ran_at(source: &str, limits: &str, action: &str, args: &[(&str, Value)]) -> Ran {
    let ran = ran_by(source, limits, action, args, 0);
    for at_hand in 1..=3 {
        let other = ran_by(source, limits, action, args, at_hand);
        assert_eq!(other.asked, ran.asked, "with elements at hand, {at_hand}");
        assert_eq!(other.from, ran.from, "with elements at hand, {at_hand}");
        let end = |ran: &Ran| (ran.how.clone(), ran.units, ran.calls);
        assert_eq!(end(&other), end(&ran), "with elements at hand, {at_hand}");
    }
    ran
}

fn ran_by(source: &str, limits: &str, action: &str, args: &[(&str, Value)], at_hand: usize) -> Ran {
    let loaded = loaded(source, limits);
    let mut run = loaded
        .start(action, record(args))
        .unwrap_or_else(|| panic!("no action `{action}`"));
    let mut desk = Desk {
        at_hand,
        ..Desk::default()
    };
    let first = run.go(None, &mut desk, &Ahead(0));
    let how = desk.goes_on(&mut run, first);
    Ran {
        asked: desk.asked,
        from: desk.from,
        how,
        units: run.units(),
        calls: run.calls(),
        spent: run.spent(),
    }
}

fn ran(source: &str, action: &str, args: &[(&str, Value)]) -> Ran {
    ran_at(source, "", action, args)
}

/// Checks what a run asked, line by line, and how it ended.
#[track_caller]
fn assert_ran(ran: &Ran, asked: &[&str], how: &str) {
    assert_eq!(ran.asked, asked, "what the run asked");
    assert_eq!(ran.how, how, "how the run ended");
}

/// Which of the things that are open a host answers first.
#[derive(Clone, Copy, Debug)]
enum First {
    /// The one that was asked first.
    Asked,
    /// The one that was asked last.
    Latest,
    /// Any one, in an order that the number fixes.
    Mixed(u64),
}

/// Goes on with a run whose host lets what it asks go on at the same time. The run
/// goes on until it waits for answers, and one thing that is open is then answered.
/// What is asked is written down as it is asked, and once more with `->` before it
/// when it is answered. Gives how the run ended, and the most that was open at a time.
fn overlaps(desk: &mut Desk, run: &mut Run, begun: Needs, first: First) -> (String, usize) {
    overlaps_until(desk, run, begun, first, None)
}

/// The same, with a host that ends the run once it has given so many answers: what is
/// open then is awaited no longer.
fn overlaps_until(
    desk: &mut Desk,
    run: &mut Run,
    begun: Needs,
    first: First,
    mut ends_after: Option<usize>,
) -> (String, usize) {
    // What is open: its number, its answer, its line, and whether a deferred step
    // asked it.
    let mut open: Vec<(u32, Reply, String, bool)> = Vec::new();
    let mut most = 0;
    let mut needs = begun;
    let mut mixed = match first {
        First::Mixed(seed) => seed,
        _ => 0,
    };
    loop {
        if matches!(needs, Needs::Answers) {
            most = most.max(open.len());
            if ends_after == Some(0) {
                ends_after = None;
                // What a deferred step asked is awaited still: that `defer` is done
                // to its end.
                open.retain(|(.., put_off)| *put_off);
                desk.asked.push("end".to_owned());
                needs = run.end(desk, &Ahead(0));
                continue;
            }
            ends_after = ends_after.map(|left| left - 1);
            assert!(!open.is_empty(), "the run waits, and nothing is open");
            let (id, reply, line, _) = match first {
                First::Asked => open.remove(0),
                First::Latest => open.pop().expect("something open"),
                First::Mixed(_) => {
                    mixed = mixed
                        .wrapping_mul(6_364_136_223_846_793_005)
                        .wrapping_add(1_442_695_040_888_963_407);
                    open.remove((mixed >> 33) as usize % open.len())
                }
            };
            desk.asked.push(format!("-> {line}"));
            desk.gives(id);
            needs = run.go(Some((id, reply)), desk, &Ahead(0));
            continue;
        }
        let put_off = matches!(needs, Needs::Call { deferred: true, .. });
        match desk.answer(needs) {
            Ok((id, reply)) => {
                let line = desk.asked.last().cloned().unwrap_or_default();
                open.push((id, reply, line, put_off));
                needs = run.go(None, desk, &Ahead(0));
            }
            // A run ends when everything that it asked is answered.
            Err(ended) => {
                assert!(open.is_empty(), "the run ended, and {open:?} is open");
                return (how(&ended), most);
            }
        }
    }
}

/// What a run asked of a host that lets things go on at the same time, and the most
/// that was open at a time.
fn overlapped(source: &str, limits: &str, action: &str, args: Given, first: First) -> (Ran, usize) {
    let loaded = loaded(source, limits);
    let mut run = loaded
        .start(action, record(args))
        .unwrap_or_else(|| panic!("no action `{action}`"));
    let mut desk = Desk::default();
    let begun = run.go(None, &mut desk, &Ahead(0));
    let (how, most) = overlaps(&mut desk, &mut run, begun, first);
    let ran = Ran {
        asked: desk.asked,
        from: desk.from,
        how,
        units: run.units(),
        calls: run.calls(),
        spent: run.spent(),
    };
    (ran, most)
}

#[test]
fn steps_follow_one_another() {
    let source = r#"
action greet(name, loud: bool = false) {
  let hello = f"hello {name}"
  say hello
  if loud { say upper(hello) level="warn" } else if name == "bo" { say "short" } else { say "quiet" }
  echo 7 as n
  return n + 1
}
"#;
    let quiet = ran(source, "greet", &[("name", Value::text("ann"))]);
    assert_ran(
        &quiet,
        &[
            r#"say text="hello ann""#,
            r#"say text="quiet""#,
            "echo value=7",
        ],
        "done 8",
    );
    // The text that the host gave as an argument; six steps begun; the text with a
    // value inside, and the text that it makes; the comparison, and the text that it
    // goes through; the sum.
    assert_eq!((quiet.calls, quiet.units), (3, 1 + 6 + 2 + 2 + 1));
    let loud = [("name", Value::text("ann")), ("loud", Value::bool(true))];
    assert_ran(
        &ran(source, "greet", &loud),
        &[
            r#"say text="hello ann""#,
            r#"say text="HELLO ANN" level="warn""#,
            "echo value=7",
        ],
        "done 8",
    );
    assert_ran(
        &ran(source, "greet", &[("name", Value::text("bo"))]),
        &[
            r#"say text="hello bo""#,
            r#"say text="short""#,
            "echo value=7",
        ],
        "done 8",
    );
}

#[test]
fn a_step_that_fails_and_its_else() {
    let source = r#"
action careful() {
  boom "busy" as got else {
    say f"{failed.code}: {failed.message}, final {failed.final}"
  }
  say f"got {got ?? "nothing"}"
  boom "refused" else { say f"final {failed.final}" }
  boom "gone" else pass
  say "after"
  boom "last"
  say "never"
}
action pass_on() {
  boom "gone" else {
    say "tidy"
    fail failed
  }
}
action own() {
  echo 1 else { fail "no echo" }
  fail {code: "no_luck", message: "none today", result: [1], final: true}
}
fn same(value) = value
action wrong() { fail same(7) }
action nested() {
  boom "outer" else {
    boom "inner" else { say failed.code }
    say failed.code
    for x in [1, 2] {
      boom "loop" else { break }
      say "never"
    }
  }
  say "after"
}
"#;
    assert_ran(
        &ran(source, "careful", &[]),
        &[
            r#"boom code="busy""#,
            r#"say text="busy: boom, final false""#,
            r#"say text="got nothing""#,
            r#"boom code="refused""#,
            r#"say text="final true""#,
            r#"boom code="gone""#,
            r#"say text="after""#,
            r#"boom code="last""#,
        ],
        "failed last: boom",
    );
    assert_ran(
        &ran(source, "pass_on", &[]),
        &[r#"boom code="gone""#, r#"say text="tidy""#],
        "failed gone: boom",
    );
    assert_ran(
        &ran(source, "own", &[]),
        &["echo value=1"],
        "failed no_luck: none today",
    );
    // In an `else` inside an `else`, `failed` is that of the nearer step, and after it
    // that of the outer one again.
    assert_ran(
        &ran(source, "nested", &[]),
        &[
            r#"boom code="outer""#,
            r#"boom code="inner""#,
            r#"say text="inner""#,
            r#"say text="outer""#,
            r#"boom code="loop""#,
            r#"say text="after""#,
        ],
        "done null",
    );
    let wrong = ran(source, "wrong", &[]);
    assert!(
        wrong.how.starts_with("failed wrong_kind: "),
        "{}",
        wrong.how
    );
}

#[test]
fn a_use_that_is_tried_again() {
    let source = r#"
action again() {
  flaky "a" times=2 retry 3 wait 2s as got
  say got
  flaky "b" times=5 retry 2 as second else { say f"gave up: {failed.code}" }
  say f"second is {second ?? "nothing"}"
  boom "refused" retry 5 else { say "final" }
  boom "gone" retry 1 wait 1s
}
"#;
    let again = ran(source, "again", &[]);
    assert_ran(
        &again,
        &[
            r#"flaky key="a" times=2"#,
            "wait 2000ms",
            r#"flaky key="a" times=2"#,
            "wait 2000ms",
            r#"flaky key="a" times=2"#,
            r#"say text="ok:a""#,
            r#"flaky key="b" times=5"#,
            r#"flaky key="b" times=5"#,
            r#"flaky key="b" times=5"#,
            r#"say text="gave up: busy""#,
            r#"say text="second is nothing""#,
            // A failure that is final is not tried again.
            r#"boom code="refused""#,
            r#"say text="final""#,
            r#"boom code="gone""#,
            "wait 1000ms",
            r#"boom code="gone""#,
        ],
        "failed gone: boom",
    );
    // Each use counts as a call.
    assert_eq!(again.calls, 13);
}

#[test]
fn a_call_for_each_element() {
    let source = r#"
action each() {
  echo x * 10 each x in [1, 2, 3, 4, 5] where x % 2 == 1 take 2 as got
  say json.text(got)
  echo 1 each x in [] as none_of
  say json.text(none_of)
  flaky f"k{x}" times=x retry 1 each x in [0, 1, 2, 3] as all else { say f"failed: {failed.message}" }
  say json.text(all)
}
fn same(value) = value
action not_a_list() { echo x each x in same(3) }
"#;
    assert_ran(
        &ran(source, "each", &[]),
        &[
            "echo value=10",
            "echo value=30",
            r#"say text="[10, 30]""#,
            r#"say text="[]""#,
            r#"flaky key="k0" times=0"#,
            r#"flaky key="k1" times=1"#,
            r#"flaky key="k1" times=1"#,
            r#"flaky key="k2" times=2"#,
            r#"flaky key="k2" times=2"#,
            // When a use fails, no further use begins.
            r#"say text="failed: `k2` is busy""#,
            r#"say text="null""#,
        ],
        "done null",
    );
    let not_a_list = ran(source, "not_a_list", &[]);
    assert!(
        not_a_list.how.starts_with("failed wrong_kind: "),
        "{}",
        not_a_list.how
    );
}

#[test]
fn loops_and_names_that_are_set() {
    let source = r#"
action loops() {
  let total = 0
  let seen = {}
  let names = []
  for x in range(10) where x % 2 == 0 take 3 {
    set total += x
    set seen[text(x)] = x
    set names += [f"n{x}"]
  }
  let i = 0
  while true {
    set i += 1
    for y in [1, 2, 3] {
      if y == 2 { break }
      set total += 100
    }
    if i >= 3 { break }
  }
  set seen.deep = {a: [1, 2]}
  set seen.deep.a[1] = 5
  set seen.deep.a[0] += 10
  let kept = seen
  set seen.deep.b = "new"
  for x in [1, 2] take 0 { say "never" }
  say json.text({total: total, names: names, i: i})
  say json.text(seen)
  say json.text(kept)
  echo 1 as n
  set n = n + 1
  return n
}
action no_field() { let a = {}; set a.b.c = 1 }
action no_element() { let a = [1]; set a[3] = 1 }
action no_place() { let a = {}; set a.n += 1 }
"#;
    assert_ran(
        &ran(source, "loops", &[]),
        &[
            r#"say text="{\"total\": 306, \"names\": [\"n0\", \"n2\", \"n4\"], \"i\": 3}""#,
            r#"say text="{\"0\": 0, \"2\": 2, \"4\": 4, \"deep\": {\"a\": [11, 5], \"b\": \"new\"}}""#,
            // A value that was given to another name before stays as it was.
            r#"say text="{\"0\": 0, \"2\": 2, \"4\": 4, \"deep\": {\"a\": [11, 5]}}""#,
            "echo value=1",
        ],
        "done 2",
    );
    for action in ["no_field", "no_element", "no_place"] {
        let failed = ran(source, action, &[]);
        assert!(
            failed.how.starts_with("failed not_there: "),
            "{action}: {}",
            failed.how
        );
    }
}

const TIDY: &str = r#"
action tidy(how) {
  defer { say "outer 1" }
  defer { say f"outer 2 after {how}" }
  if how == "inner" {
    defer { say "inner" }
    say "in if"
  }
  for x in [1, 2] {
    defer { say f"loop {x}" }
    if how == "break" and x == 1 { break }
  }
  if how == "return" { return "early" }
  if how == "fail" { fail "wanted" }
  if how == "stop" { stop }
  if how == "boom" { boom "gone" }
  defer { say "outer 3" }
  say "end"
}
"#;

#[test]
fn deferred_steps_are_done_however_a_block_is_left() {
    let rows: [(&str, &[&str], &str); 7] = [
        (
            "end",
            &[
                "loop 1",
                "loop 2",
                "end",
                "outer 3",
                "outer 2 after end",
                "outer 1",
            ],
            "done null",
        ),
        (
            "inner",
            &[
                "in if",
                "inner",
                "loop 1",
                "loop 2",
                "end",
                "outer 3",
                "outer 2 after inner",
                "outer 1",
            ],
            "done null",
        ),
        (
            "break",
            &["loop 1", "end", "outer 3", "outer 2 after break", "outer 1"],
            "done null",
        ),
        (
            "return",
            &["loop 1", "loop 2", "outer 2 after return", "outer 1"],
            r#"done "early""#,
        ),
        (
            "fail",
            &["loop 1", "loop 2", "outer 2 after fail", "outer 1"],
            "failed failed: wanted",
        ),
        (
            "stop",
            &["loop 1", "loop 2", "outer 2 after stop", "outer 1"],
            "done null",
        ),
        (
            "boom",
            &["loop 1", "loop 2", "BOOM", "outer 2 after boom", "outer 1"],
            "failed gone: boom",
        ),
    ];
    for (way, said, ended) in rows {
        let ran = ran(TIDY, "tidy", &[("how", Value::text(way))]);
        let asked: Vec<String> = said
            .iter()
            .map(|text| match *text {
                "BOOM" => r#"boom code="gone""#.to_owned(),
                text => format!("say text=\"{text}\""),
            })
            .collect();
        assert_eq!(ran.asked, asked, "{way}");
        assert_eq!(ran.how, ended, "{way}");
    }
}

#[test]
fn continue_ends_the_turn_of_a_loop_and_the_loop_goes_on() {
    // The steps that the turn put off are done, the steps after `continue` are not,
    // and the loop has its next turn: a `for` over a list, with `take`, and one
    // inside another, where the inner loop alone goes on.
    let source = r#"
action odd() {
  for x in [1, 2, 3, 4] {
    defer { say f"tidy {x}" }
    echo x as got else { continue }
    if got % 2 == 0 { continue }
    say f"odd {x}"
  }
  say "end"
}
action taken() {
  for x in [1, 2, 3, 4] take 2 {
    if x == 1 { continue }
    say f"turn {x}"
  }
}
action inner() {
  for x in [1, 2] {
    for y in [1, 2, 3] {
      if y == 2 { continue }
      say f"{x}.{y}"
    }
    say f"after {x}"
  }
}
"#;
    let said = |texts: &[&str]| -> Vec<String> {
        texts
            .iter()
            .map(|text| match text.strip_prefix("echo ") {
                Some(n) => format!("echo value={n}"),
                None => format!("say text=\"{text}\""),
            })
            .collect()
    };
    let ran_odd = ran(source, "odd", &[]);
    assert_eq!(
        ran_odd.asked,
        said(&[
            "echo 1", "odd 1", "tidy 1", "echo 2", "tidy 2", "echo 3", "odd 3", "tidy 3", "echo 4",
            "tidy 4", "end",
        ])
    );
    assert_eq!(ran_odd.how, "done null");
    // An element that had its turn counts for `take`, whatever ended the turn.
    assert_eq!(ran(source, "taken", &[]).asked, said(&["turn 2"]));
    assert_eq!(
        ran(source, "inner", &[]).asked,
        said(&["1.1", "1.3", "after 1", "2.1", "2.3", "after 2"])
    );
}

#[test]
fn a_step_that_fails_in_a_defer() {
    let source = r#"
action untidy() {
  defer { say "first" }
  defer {
    boom "in_defer"
    say "skipped"
  }
  defer { boom "taken" else { say "went on" } }
  return 1
}
action twice() {
  defer { boom "second" }
  defer { boom "third" }
  boom "first"
}
action inner() {
  defer { boom "in_defer" }
  say "inner"
}
action outer() {
  inner else { say f"took {failed.code}" }
  say "after"
}
"#;
    // The others are still done, and the run then ends as failed.
    assert_ran(
        &ran(source, "untidy", &[]),
        &[
            r#"boom code="taken""#,
            r#"say text="went on""#,
            r#"boom code="in_defer""#,
            r#"say text="first""#,
        ],
        "failed in_defer: boom",
    );
    // A run that fails more than once ends with its first failure.
    assert_ran(
        &ran(source, "twice", &[]),
        &[
            r#"boom code="first""#,
            r#"boom code="third""#,
            r#"boom code="second""#,
        ],
        "failed first: boom",
    );
    // What a deferred step of an action failed with is the failure of its use.
    assert_ran(
        &ran(source, "outer", &[]),
        &[
            r#"say text="inner""#,
            r#"boom code="in_defer""#,
            r#"say text="took in_defer""#,
            r#"say text="after""#,
        ],
        "done null",
    );
}

#[test]
fn actions_of_the_file_inside_one_another() {
    let source = r#"
action outer() {
  double 2 as a
  double n=a as b
  say f"{a} and {b}"
  _helper as c else { say f"helper failed: {failed.code}" }
  say f"c is {c ?? "nothing"}"
  nothing as d
  say json.text(d)
  quit
  say "never"
}
action double(n: int, by: int = 2) {
  defer { say f"doubled {n}" }
  return n * by
}
action _helper() { boom "gone" }
action nothing() { let a = 1 }
action quit() {
  defer { say "quit is left" }
  stop
}
action down(n: int) {
  if n == 0 { return 0 }
  down n - 1 as below
  return below + 1
}
"#;
    let loaded = loaded(source, "");
    // An action whose name begins with `_` is the file's own.
    let given: Vec<&str> = loaded.actions().collect();
    assert_eq!(given, ["outer", "double", "nothing", "quit", "down"]);
    assert!(loaded.start("_helper", Record::default()).is_none());
    assert!(loaded.start("other", Record::default()).is_none());
    assert_ran(
        &ran(source, "outer", &[]),
        &[
            r#"say text="doubled 2""#,
            r#"say text="doubled 4""#,
            r#"say text="4 and 8""#,
            r#"boom code="gone""#,
            r#"say text="helper failed: gone""#,
            r#"say text="c is nothing""#,
            r#"say text="null""#,
            // `stop` ends the run, and not the action alone.
            r#"say text="quit is left""#,
        ],
        "done null",
    );
    // The action that a host begins stands at the first level, and 64 stand inside
    // one another at most.
    assert_eq!(ran(source, "down", &[("n", Value::Int(63))]).how, "done 63");
    let deep = ran(source, "down", &[("n", Value::Int(64))]);
    assert!(deep.how.starts_with("failed limit: "), "{}", deep.how);
}

#[test]
fn an_argument_in_brackets_is_what_was_written() {
    // One value in brackets after the name is the main argument, as it is without
    // them. The reader looks at such brackets twice, first for the arguments of
    // another language, and must find the same value the second time.
    let source = r#"
action main() {
  say("plain")
  say('single')
  say(f"with {1 + 1} values")
  say(f"{"abc" matches re"b"}")
  a_text("a text")
  a_record({"a key": "and a text"})
  a_list(["one", 'two'])
  say ("after a space")
}
action a_text(value) { say value }
action a_record(value: record) { say json.text(value) }
action a_list(value: list) { say json.text(value) }
"#;
    assert_ran(
        &ran(source, "main", &[]),
        &[
            r#"say text="plain""#,
            r#"say text="single""#,
            r#"say text="with 2 values""#,
            r#"say text="true""#,
            r#"say text="a text""#,
            r#"say text="{\"a key\": \"and a text\"}""#,
            r#"say text="[\"one\", \"two\"]""#,
            r#"say text="after a space""#,
        ],
        "done null",
    );
    // The other place where the reader goes back: a name that is given a value
    // without `set`. What is told is told once, with the text as it was written.
    let found = refused("action main() {\n  let r = {\"k\": 1}\n  r[\"k\"] += 1\n}\n");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("`set` stands before a name"), "{found:?}");
}

#[test]
fn arguments_that_do_not_fit() {
    let source = r#"
action picky(level) { say "x" level=level }
action typed(n: int, t = "x", way: "up" | "down" = "up") { say f"{n} {t} {way}" }
action passes(v) { typed n=same(v) }
action list_of(v) { typed 1 way=same(v) }
fn same(value) = value
"#;
    let rows: [(&str, Given<'_>, &str); 9] = [
        // Of an action of a pack, at use.
        (
            "picky",
            &[("level", Value::text("loud"))],
            "failed bad_arguments",
        ),
        ("picky", &[("level", Value::text("warn"))], "done null"),
        // Of the action that a host begins.
        ("typed", &[], "failed bad_arguments: `typed` needs `n`"),
        (
            "typed",
            &[("n", Value::Int(1)), ("m", Value::Int(2))],
            "failed bad_arguments: `typed` has no parameter `m`",
        ),
        ("typed", &[("n", Value::text("1"))], "failed bad_arguments"),
        (
            "typed",
            &[("n", Value::Int(1)), ("way", Value::text("left"))],
            "failed bad_arguments",
        ),
        (
            "typed",
            &[("n", Value::Int(1)), ("t", Value::Int(1))],
            "failed bad_arguments",
        ),
        // Of an action of the file, at use.
        ("passes", &[("v", Value::text("1"))], "failed bad_arguments"),
        (
            "list_of",
            &[("v", Value::text("left"))],
            "failed bad_arguments",
        ),
    ];
    for (action, args, ended) in rows {
        let ran = ran(source, action, args);
        assert!(ran.how.starts_with(ended), "{action} {args:?}: {}", ran.how);
        if ended.starts_with("failed") {
            assert_eq!(ran.asked, [""; 0], "{action} {args:?}");
        }
    }
    let typed = ran(
        source,
        "typed",
        &[("n", Value::Int(1)), ("way", Value::text("down"))],
    );
    assert_ran(&typed, &[r#"say text="1 x down""#], "done null");
}

/// A name that is too long for a message is written by how it begins, by whomever it was
/// given: as the place that a `set` changes, as a field of an argument whose schema has
/// no more fields, and as an argument of the action that a host begins.
#[test]
fn a_long_name_is_written_in_short() {
    let source = r#"
action deep(t) {
  let r = {}
  set r[t].a = 1
}
action more(t) {
  let r = {}
  set r[t] += 1
}
action closed(t) { put to={(t): 1} }
"#;
    let pack = r#"{"pack": "p", "actions": [{"name": "put", "params": {"type": "object",
        "properties": {"to": {"type": "object", "properties": {"a": {}},
        "additionalProperties": false}}}}]}"#;
    let packs = vec![Pack::from_json(pack).expect("the pack")];
    let place = Place::from_json(r#"{"place": "run", "level": 3, "packs": ["p"]}"#);
    let host = Host::new(place.expect("the place"), packs).expect("the host");
    let loaded = load("long.cotl", source, &host, &mut NoFiles).expect("the file");
    let long = "é".repeat(200_000);
    let short = format!("`{}…`", "é".repeat(100));
    let how = |action: &str, args: &[(&str, Value)]| {
        let mut run = loaded.start(action, record(args)).expect("the action");
        match run.go(None, &mut Desk::default(), &Ahead(0)) {
            Needs::Failed(failure) => failure.message.clone(),
            other => panic!("{action}: {other:?}"),
        }
    };
    let name = [("t", Value::text(&*long))];
    let no_field = format!("the record has no field {short}");
    assert_eq!(how("deep", &name), no_field);
    assert_eq!(how("more", &name), no_field);
    assert_eq!(
        how("closed", &name),
        format!("`to` of `put` has no field {short}")
    );
    assert_eq!(
        how("deep", &[(&long, Value::None)]),
        format!("`deep` has no parameter {short}")
    );
}

#[test]
fn the_units_of_steps() {
    // One for each step begun, each test of a `while` and each element gone through,
    // beside those of the values.
    let rows = [
        ("let a = 1", 1),
        ("let a = 1; let b = a + 1", 3),
        ("if 1 > 2 { let a = 1 }", 2),
        ("if 1 < 2 { let a = 1 }", 3),
        // The `for`, the three elements gone through, and a step for each.
        ("for x in xs { let a = x }", 1 + 3 + 3),
        // The same, with the value after `where` for each and a step for two.
        ("for x in xs where x > 1 { let a = x }", 1 + 3 + 3 + 2),
        // With `take`, the elements that are gone through until two were taken.
        (
            "for x in xs where x > 1 take 1 { let a = x }",
            1 + 2 + 2 + 1,
        ),
        // The `let`, the `while`, three tests of an operation each, and two turns: a
        // `set` with its sum, and a `let`.
        (
            "let i = 0; while i < 2 { set i += 1; let a = i }",
            1 + 1 + 3 * 2 + 2 * 3,
        ),
        ("say \"x\"", 1),
        // The call, the three elements gone through, and nothing more for a use.
        ("say \"x\" each x in xs", 1 + 3),
        // A `set` of a place is one operation.
        ("let r = {}; set r.a = 1", 1 + 1 + 1 + 1),
        ("defer { let a = 1 }; let b = 2", 3),
        // What an action gave counts as what made it: here a text of three bytes.
        ("echo \"abc\" as t", 1 + 1),
        // The list that is written, and the two elements of the one that came back.
        ("echo [1, 2] as t", 1 + 3 + 2),
        // And so does the message of a failure.
        ("boom \"gone\" else pass", 1 + 1),
        ("wait 1s", 1),
        ("wait until true up to 1s", 1),
        // The `for`, three elements gone through, and a step for each.
        ("for n in numbers(3) { let a = n }", 1 + 3 + 3),
        // The same, and each element is a text that the host made.
        ("for l in lines { let a = l }", 1 + 3 * 2 + 3),
        ("return 1 + 1", 2),
    ];
    for (steps, units) in rows {
        // A `let` of the file is computed where it is read: the list that is written,
        // with its three elements.
        let source = format!("let xs = [1, 2, 3]\naction counted() {{ {steps} }}");
        let of_list = if steps.contains("in xs") { 4 } else { 0 };
        let ran = ran(&source, "counted", &[]);
        assert!(ran.how.starts_with("done"), "{steps}: {}", ran.how);
        assert_eq!(ran.units, units + of_list, "{steps}");
    }
}

/// A list that is given to a parameter of type `words` is gone through, at each use and
/// for the value after `=` too, and one of another kind of element fails the use.
#[test]
fn a_list_for_words_counts_its_elements() {
    let source = |kind: &str| {
        format!(
            "fn size(args: {kind}) = len(args)\naction inner(args: {kind} = [\"a\", \"b\", \"c\"]) {{ return size(args) }}\naction main(args: {kind}, times: int = 1) {{\n  let sum = 0\n  for at in range(times) {{\n    inner args as n\n    set sum += n\n  }}\n  inner as n\n  return sum + n\n}}\n"
        )
    };
    let texts = |count: usize| Value::list(vec![Value::text("a"); count]);
    for (count, times) in [(0, 1), (5, 1), (100, 1), (100, 4)] {
        let args = [("args", texts(count)), ("times", Value::Int(times))];
        let list = ran(&source("list"), "main", &args);
        let words = ran(&source("words"), "main", &args);
        assert_eq!(words.how, list.how);
        // `main` is given the list once, and `inner` and `size` each time. The three
        // of the value after `=` go through `inner` and `size` once.
        let through = count as u64 * (1 + 2 * times as u64) + 2 * 3;
        assert_eq!(words.units, list.units + through, "{count} {times}");
    }
    // The work of a loop that hands on a long list is held to the limit.
    let args = [("args", texts(500)), ("times", Value::Int(1000))];
    let held = ran_at(&source("words"), ", \"units\": 100000", "main", &args);
    assert_eq!(
        held.how,
        "failed limit: the work passed the limit of 100000 units"
    );
    let held = ran_at(&source("list"), ", \"units\": 100000", "main", &args);
    assert!(held.how.starts_with("done"), "{}", held.how);
    // What is no text is refused at the use, and where a host begins the action.
    let mixed = Value::list(vec![Value::text("a"), Value::Int(1)]);
    let given = ran(&source("words"), "main", &[("args", mixed.clone())]);
    assert_eq!(
        given.how,
        "failed bad_arguments: an element of `args` of `main` takes a text, and this is an int"
    );
    let source = "action to(args: words) { stop }\naction main(args: list) {\n  to args else { return failed.message }\n}\n";
    let used = ran(source, "main", &[("args", mixed)]);
    assert!(
        used.how
            .contains("an element of `args` of `to` takes a text, and this is an int"),
        "{}",
        used.how
    );
}

/// The elements are counted before they are looked at: which of them does not fit
/// changes nothing, at a use whose failure is taken and where a host begins the action.
#[test]
fn a_list_for_words_counts_alike_where_an_element_does_not_fit() {
    let bad = |count: usize, at: usize| {
        let element = |n: usize| {
            if n == at {
                Value::Int(1)
            } else {
                Value::text("a")
            }
        };
        Value::list((0..count).map(element).collect())
    };
    let used = |kind: &str, args: Value| {
        let source = format!(
            "action to(args: {kind}) {{ stop }}\naction main(r: record) {{\n  to r.args else {{ return failed.code }}\n}}\n"
        );
        ran(
            &source,
            "main",
            &[("r", Value::Record(record(&[("args", args)])))],
        )
    };
    let begun = |kind: &str, args: Value| {
        ran(
            &format!("action main(args: {kind}) {{ stop }}"),
            "main",
            &[("args", args)],
        )
    };
    for count in [1, 4, 300] {
        for at in [0, count / 2, count - 1] {
            // A list for an `int` is refused by its kind, and counts nothing for that.
            let (words, int) = (used("words", bad(count, at)), used("int", bad(count, at)));
            assert_eq!(words.how, int.how);
            assert!(words.how.contains("bad_arguments"), "{}", words.how);
            assert_eq!(
                words.units,
                int.units + count as u64,
                "a use, {at} of {count}"
            );
            let (words, int) = (begun("words", bad(count, at)), begun("int", bad(count, at)));
            assert!(
                words.how.starts_with("failed bad_arguments: an element"),
                "{}",
                words.how
            );
            assert_eq!(
                words.units,
                int.units + count as u64,
                "a host, {at} of {count}"
            );
        }
    }
}

#[test]
fn an_action_that_failed_holds_nothing_that_is_changed_later() {
    // `inner` read the list before the value of its `let` failed. The list has one holder
    // again where `main` goes on: the element is added in place and counts as one,
    // however long the list is.
    let source = r#"
fn small(n: int) {
  if n > 2 { fail "past two" }
  return n
}
fn word(n: int) = if small(n) == 1 then "one" else n
action inner(list: list, n: int) { let got = list and word(n) }
action main(list: list, n: int) {
  let own = list + [0]
  inner own n=n else pass
  set own += [1]
  return len(own)
}
"#;
    let list = |count: i64| Value::list((0..count).map(Value::Int).collect());
    let at = |count: i64, n: i64| {
        let args = [("list", list(count)), ("n", Value::Int(n))];
        ran(source, "main", &args)
    };
    assert_eq!(at(10, 3).how, "done 12");
    // What the longer list costs is the same whether `inner` failed or not.
    let more = |n: i64| at(200, n).units - at(10, n).units;
    assert_eq!(more(3), more(2));
}

/// The engine holds itself to it, after each step, that no place has a value that was read.
#[test]
fn what_a_replacement_of_so_many_is_given_is_let_go() {
    let source = r#"
action main(t: text) {
  let one = re.replace(t + "-b", re"-", pad("", len(t)) + ".", exactly=len(t))
  let two = re.replace(t + "-c", re"-", m => m.text + ">", exactly=len(t))
  let three = re.replace(t + "-b", re"-", ".", exactly=len(t) + 1) ?? "none"
  return join([one, two, three, replace(t + "-d", "-", "+", exactly=1)], " ")
}
"#;
    let ran = ran(source, "main", &[("t", Value::text("a"))]);
    assert_ran(&ran, &[], "done \"a .b a->c none a+d\"");
}

/// The same of what a declared record reads, whether it fits or not.
#[test]
fn what_a_record_is_read_from_is_let_go() {
    let source = r#"
record release { name: text, size: int = 0 }
action main(t: text) {
  let whole = release({name: t + "1", size: len(t)})
  let filled = release({name: t + "2"}).size
  let unfit = release(json.parse("{}")) ?? "none"
  return join([whole.name, text(filled), unfit, release({name: t + "3"}).name], " ")
}
"#;
    let ran = ran(source, "main", &[("t", Value::text("a"))]);
    assert_ran(&ran, &[], "done \"a1 0 none a3\"");
}

#[test]
fn a_run_at_the_limit_of_its_units() {
    let source = r#"
action spin() {
  defer { say "tidy" }
  while true { let x = 1 }
}
action spin_twice() {
  defer { say "not done" }
  defer { while true { let y = 1 } }
  defer { say "done first" }
  while true { let x = 1 }
}
action taken() {
  echo [x for x in range(2000)] else pass
  say "never"
}
action patient() {
  for x in range(5) {
    let a = [y for y in range(50)]
    wait 1s
  }
  return "in time"
}
"#;
    let limits = ", \"units\": 1000";
    let spin = ran_at(source, limits, "spin", &[]);
    assert_ran(
        &spin,
        &[r#"say text="tidy""#],
        "failed limit: the work passed the limit of 1000 units",
    );
    // Past their tenth, the deferred steps that are left are not done.
    let twice = ran_at(source, limits, "spin_twice", &[]);
    assert_ran(
        &twice,
        &[r#"say text="done first""#],
        "failed limit: the work passed the limit of 1000 units",
    );
    assert!((1100..1110).contains(&twice.units), "{}", twice.units);
    // What they did is beside what the run counted toward its limit, which it came to.
    assert_eq!((spin.spent.units, twice.spent.units), (1000, 1000));
    // No `else` takes a limit.
    let taken = ran_at(source, limits, "taken", &[]);
    assert_ran(
        &taken,
        &[],
        "failed limit: the work passed the limit of 1000 units",
    );
    // A tenth of five units is one, which the step that was put off takes.
    let few = ran_at(source, ", \"units\": 5", "spin", &[]);
    assert_ran(
        &few,
        &[r#"say text="tidy""#],
        "failed limit: the work passed the limit of 5 units",
    );
    // The work of a run is counted between two waits.
    let patient = ran_at(source, ", \"units\": 200", "patient", &[]);
    assert_eq!(patient.how, r#"done "in time""#);
    assert!(patient.units > 500, "{}", patient.units);
    assert!(
        (50..150).contains(&patient.spent.units),
        "{}",
        patient.spent.units
    );
}

#[test]
fn a_run_at_the_limit_of_its_calls() {
    let source = r#"
action many() {
  defer { say "tidy 1" }
  defer { say "tidy 2" }
  defer { say "tidy 3" }
  for x in range(100) { say text(x) }
}
action sly() {
  for x in range(100) { say text(x) else pass }
  say "never"
}
"#;
    let limits = ", \"calls\": 20";
    let many = ran_at(source, limits, "many", &[]);
    assert_eq!(
        many.how,
        "failed limit: the run passed the limit of 20 calls"
    );
    // The deferred steps have a tenth of the calls beside them, which is two.
    assert_eq!(many.asked.len(), 22);
    assert_eq!(
        many.asked[20..],
        [r#"say text="tidy 3""#, r#"say text="tidy 2""#]
    );
    assert_eq!((many.calls, many.spent.calls), (22, 20));
    let sly = ran_at(source, limits, "sly", &[]);
    assert_eq!(
        sly.how,
        "failed limit: the run passed the limit of 20 calls"
    );
    assert_eq!(sly.asked.len(), 20);
}

#[test]
fn a_run_that_waits() {
    let source = r#"
action waits() {
  wait 1s
  wait until ticks >= 3 up to 5m
  say f"ticks {ticks}"
  wait until ticks >= 100 up to 10s else { say f"late: {failed.code}" }
  wait until false up to 1s else pass
  wait until true up to 1s
  wait until [][0] up to 1h else { say f"no value: {failed.code}" }
  wait until ticks >= 1000 up to 2s
  say "never"
}
fn same(value) = value
action no_time() { wait same(3) }
action no_limit() { wait until true up to same("1s") }
"#;
    assert_ran(
        &ran(source, "waits", &[]),
        &[
            "wait 1000ms",
            "until 300000ms",
            "until 300000ms again",
            r#"say text="ticks 3""#,
            "until 10000ms",
            r#"say text="late: timeout""#,
            "until 1000ms",
            // A value that fails is the failure of the step, and the host is not asked.
            r#"say text="no value: not_there""#,
            "until 2000ms",
        ],
        "failed timeout: the value of `wait until` did not hold within its limit",
    );
    for action in ["no_time", "no_limit"] {
        let failed = ran(source, action, &[]);
        assert!(
            failed.how.starts_with("failed wrong_kind: "),
            "{action}: {}",
            failed.how
        );
    }
}

#[test]
fn a_run_that_its_host_ends() {
    let source = r#"
action long() {
  defer { say "tidy outer" }
  for x in [1, 2] {
    defer { say f"tidy {x}" }
    echo x
    wait 1h
  }
  say "never"
}
action bad_end() {
  defer { boom "gone" }
  defer { say "tidy" }
  wait 1h
}
"#;
    let loaded = loaded(source, "");
    let zone = Ahead(0);

    // The run leaves every block that it is in, the innermost first.
    let mut desk = Desk::default();
    let mut run = loaded.start("long", Record::default()).expect("the action");
    let first = run.go(None, &mut desk, &zone);
    let reply = desk.answer(first).expect("the use of `echo`");
    let waits = run.go(Some(reply), &mut desk, &zone);
    assert!(matches!(waits, Needs::Wait { .. }), "{waits:?}");
    let ended = run.end(&mut desk, &zone);
    assert_eq!(desk.goes_on(&mut run, ended), "stopped");
    assert_eq!(
        desk.asked,
        [
            "echo value=1",
            r#"say text="tidy 1""#,
            r#"say text="tidy outer""#
        ]
    );
    // A run that has ended goes on no more.
    let after = run.go(None, &mut desk, &zone);
    assert!(how(&after).starts_with("failed refused: "), "{after:?}");
    let after = run.end(&mut desk, &zone);
    assert!(how(&after).starts_with("failed refused: "), "{after:?}");

    // A deferred step that fails then is the failure of the run.
    let mut desk = Desk::default();
    let mut run = loaded
        .start("bad_end", Record::default())
        .expect("the action");
    let waits = run.go(None, &mut desk, &zone);
    assert!(matches!(waits, Needs::Wait { .. }), "{waits:?}");
    let ended = run.end(&mut desk, &zone);
    assert_eq!(desk.goes_on(&mut run, ended), "failed gone: boom");
    assert_eq!(desk.asked, [r#"say text="tidy""#, r#"boom code="gone""#]);

    // A run that has not begun has nothing to do.
    let mut run = loaded.start("long", Record::default()).expect("the action");
    assert_eq!(how(&run.end(&mut Desk::default(), &zone)), "stopped");
}

/// Goes on with a run until it asks for the call with this text, and has its host
/// end it there, before the call is answered. Where the run awaits the call still,
/// which a deferred step made, it is answered then. Gives how the run ended.
fn ended_at(desk: &mut Desk, run: &mut Run, at: &str) -> String {
    let mut needs = run.go(None, desk, &Ahead(0));
    loop {
        let put_off = matches!(needs, Needs::Call { deferred: true, .. });
        let reply = match desk.answer(needs) {
            Ok(reply) => reply,
            Err(ended) => panic!("the run ended before `{at}`: {ended:?}"),
        };
        if desk.asked.last().is_some_and(|asked| asked == at) {
            desk.asked.push("end".to_owned());
            needs = match run.end(desk, &Ahead(0)) {
                Needs::Answers => {
                    assert!(put_off, "a run that was ended awaits `{at}` still");
                    run.go(Some(reply), desk, &Ahead(0))
                }
                other => {
                    assert!(
                        !put_off,
                        "the run gave up `{at}`, which a deferred step asked"
                    );
                    other
                }
            };
            return desk.goes_on(run, needs);
        }
        desk.gives(reply.0);
        needs = run.go(Some(reply), desk, &Ahead(0));
    }
}

/// A run that its host ends in the middle of deferred steps does that `defer` to
/// its end, with the call that it awaits, and leaves its blocks where the `defer`
/// is over.
#[test]
fn a_run_that_its_host_ends_in_a_defer_does_that_defer_to_its_end() {
    let source = r#"
action tidies() {
  defer { say "outer" }
  for x in [1, 2] {
    defer { say f"last {x}" }
    defer {
      say f"first {x}"
      say f"second {x}"
    }
    echo x
  }
  say "never"
  return 4
}
action over() {
  defer {
    say "a"
    say "b"
  }
  return 4
}
action fails() {
  defer { say "outer" }
  defer {
    say "a"
    boom "gone"
    say "never"
  }
  echo 0
}
action takes() {
  defer { say "outer" }
  defer {
    say "a"
    boom "gone" else { say "taken" }
    say "then"
  }
  echo 0
}
action _undo(x: int) {
  defer { say f"undone {x}" }
  say f"undo {x}"
  say f"more {x}"
}
action uses() {
  defer { say "outer" }
  defer {
    _undo 1
    say "after"
  }
  echo 0
}
action _inner() {
  defer {
    say "a"
    say "b"
  }
  echo 1
}
action asks() {
  defer { say "outer" }
  _inner else { say "never" }
  say "never"
}
"#;
    let loaded = loaded(source, "");
    let ended = |action: &str, at: &str| {
        let mut desk = Desk::default();
        let mut run = loaded.start(action, Record::default()).expect("the action");
        let how = ended_at(&mut desk, &mut run, at);
        (desk.asked.join("; "), how)
    };
    let stopped = |asked: &str| (asked.to_owned(), "stopped".to_owned());

    // The rest of the `defer` is done, then the others of its block, and then those
    // of the blocks around it. No further turn of the `for` begins.
    assert_eq!(
        ended("tidies", r#"say text="first 1""#),
        stopped(
            r#"echo value=1; say text="first 1"; end; say text="second 1"; say text="last 1"; say text="outer""#
        )
    );
    // Ended at the last step of a `defer`, the run leaves its blocks once that step
    // is answered.
    assert_eq!(
        ended("tidies", r#"say text="second 1""#),
        stopped(
            r#"echo value=1; say text="first 1"; say text="second 1"; end; say text="last 1"; say text="outer""#
        )
    );
    assert_eq!(
        ended("tidies", r#"say text="last 1""#),
        stopped(
            r#"echo value=1; say text="first 1"; say text="second 1"; say text="last 1"; end; say text="outer""#
        )
    );
    // A call that no deferred step made is awaited no longer, as before.
    assert_eq!(
        ended("tidies", "echo value=1"),
        stopped(
            r#"echo value=1; end; say text="first 1"; say text="second 1"; say text="last 1"; say text="outer""#
        )
    );
    // A run that its host ends is never done: also one whose last `defer` it was,
    // with a value to give.
    assert_eq!(
        ended("over", r#"say text="a""#),
        stopped(r#"say text="a"; end; say text="b""#)
    );
    // A step of the `defer` that fails then ends the `defer`, as it would have: the
    // others are done, and the run has failed.
    assert_eq!(
        ended("fails", r#"say text="a""#),
        (
            r#"echo value=0; say text="a"; end; boom code="gone"; say text="outer""#.to_owned(),
            "failed gone: boom".to_owned()
        )
    );
    // And an `else` in the `defer` takes the failure of its step, as it would have.
    assert_eq!(
        ended("takes", r#"say text="a""#),
        stopped(
            r#"echo value=0; say text="a"; end; boom code="gone"; say text="taken"; say text="then"; say text="outer""#
        )
    );
    // An action that a deferred step uses is a part of that `defer`: its steps are
    // done, with its own deferred steps, and the `defer` goes on after it.
    assert_eq!(
        ended("uses", r#"say text="undo 1""#),
        stopped(
            r#"echo value=0; say text="undo 1"; end; say text="more 1"; say text="undone 1"; say text="after"; say text="outer""#
        )
    );
    assert_eq!(
        ended("uses", r#"say text="undone 1""#),
        stopped(
            r#"echo value=0; say text="undo 1"; say text="more 1"; say text="undone 1"; end; say text="after"; say text="outer""#
        )
    );
    // The use that the `defer` stands in is left once the `defer` is over, and no
    // `else` of the step that began it takes that.
    assert_eq!(
        ended("asks", r#"say text="a""#),
        stopped(r#"echo value=1; say text="a"; end; say text="b"; say text="outer""#)
    );
}

/// A host that ended a run in the middle of deferred steps may find that what the
/// deferred step awaited failed while it ended that: the step has failed, which
/// ends its `defer`, the others are done, and the run has failed with it.
#[test]
fn a_deferred_call_that_fails_after_the_end_ends_its_defer() {
    let source = r#"
action tidies() {
  defer { say "outer" }
  defer {
    say "first"
    say "second"
  }
  defer { say "inner" }
  echo 1
}
"#;
    let loaded = loaded(source, "");
    let mut desk = Desk::default();
    let mut run = loaded
        .start("tidies", Record::default())
        .expect("the action");
    let zone = Ahead(0);
    let mut needs = run.go(None, &mut desk, &zone);
    let id = loop {
        let reply = desk.answer(needs).expect("the run goes on");
        if desk
            .asked
            .last()
            .is_some_and(|asked| asked == r#"say text="first""#)
        {
            break reply.0;
        }
        desk.gives(reply.0);
        needs = run.go(Some(reply), &mut desk, &zone);
    };
    desk.asked.push("end".to_owned());
    assert!(matches!(run.end(&mut desk, &zone), Needs::Answers));
    let broke = Failure::new(FailureCode::Failed, "it broke");
    let needs = run.end_failed(id, broke, &mut desk, &zone);
    let how = desk.goes_on(&mut run, needs);
    assert_eq!(
        desk.asked.join("; "),
        r#"echo value=1; say text="inner"; say text="first"; end; say text="outer""#
    );
    assert_eq!(how, "failed failed: it broke");
}

/// What ends a loop in the middle of it, at a use that its host was asked for: what is around
/// the loop has its names as they were then, and goes on from there.
#[test]
fn a_loop_ends_where_it_waits_for_its_host() {
    let source = r#"
action sums() {
  let sum = 0
  let seen = []
  defer { say f"tidy {sum} {len(seen)}" }
  for x in [1, 2, 3] {
    set sum += x
    echo [x] as got
    set seen += got
  }
  return seen
}
action around() {
  let left = 2
  while left > 0 {
    set left = left - 1
    sums else { say f"else {failed.message} {left}" }
  }
}
"#;
    // What the host does at the second `echo`, given its number.
    type Does = fn(&mut Run, u32, &mut Desk) -> Needs;
    let zone = &Ahead(0);
    let run_of = |action: &str, limits: &str, does: Does| {
        let loaded = loaded(source, limits);
        let mut run = (loaded.start_checked(action, Record::default())).expect("the action");
        let mut desk = Desk::default();
        let mut needs = run.go(None, &mut desk, zone);
        loop {
            let (id, reply) = match desk.answer(needs) {
                Ok(answer) => answer,
                Err(ended) => {
                    let line = match &ended {
                        Needs::Failed(failure) => failure.at.as_ref().map(|at| at.line),
                        _ => None,
                    };
                    return (desk.asked, how(&ended), line);
                }
            };
            needs = if desk
                .asked
                .last()
                .is_some_and(|line| line == "echo value=[2]")
            {
                does(&mut run, id, &mut desk)
            } else {
                run.go(Some((id, reply)), &mut desk, zone)
            };
        }
    };
    let gives: Does = |run, id, desk| {
        let gave = Reply::Gave(Value::list(vec![Value::Int(2)]));
        run.go(Some((id, gave)), desk, &Ahead(0))
    };
    let fails: Does = |run, id, desk| {
        let failure = Failure::new(FailureCode::named("busy"), "it broke");
        run.go(Some((id, Reply::Failed(failure))), desk, &Ahead(0))
    };
    let ends: Does = |run, _, desk| run.end(desk, &Ahead(0));
    let ends_failed: Does = |run, id, desk| {
        let failure = Failure::new(FailureCode::named("busy"), "it broke");
        run.end_failed(id, failure, desk, &Ahead(0))
    };
    let misled: Does =
        |run, id, desk| run.go(Some((id + 1, Reply::Gave(Value::None))), desk, &Ahead(0));
    let of_another_sort: Does = |run, id, desk| run.go(Some((id, Reply::Go)), desk, &Ahead(0));
    let too_large: Does = |run, id, desk| {
        let gave = Value::text("x".repeat(2_000_000));
        run.go(Some((id, Reply::Gave(gave))), desk, &Ahead(0))
    };
    let not_yet: Does = |run, id, desk| {
        // Without an answer it waits as it did.
        for _ in 0..2 {
            let needs = run.go(None, desk, &Ahead(0));
            assert!(matches!(needs, Needs::Answers), "{needs:?}");
        }
        let gave = Reply::Gave(Value::list(vec![Value::Int(2)]));
        run.go(Some((id, gave)), desk, &Ahead(0))
    };
    let told = "failed refused: the host answered what the run did not ask";
    // A failure that the host ends the run with is told as it came, with no place of its own.
    for (what, does, tidy, end, line) in [
        ("gives", gives, "6 3", "done [1, 2, 3]", None),
        ("not yet", not_yet, "6 3", "done [1, 2, 3]", None),
        ("fails", fails, "3 1", "failed busy: it broke", Some(8)),
        ("ends", ends, "3 1", "stopped", None),
        (
            "ends failed",
            ends_failed,
            "3 1",
            "failed busy: it broke",
            None,
        ),
        ("misled", misled, "3 1", told, Some(8)),
        ("of another sort", of_another_sort, "3 1", told, Some(8)),
        (
            "too large",
            too_large,
            "3 1",
            "failed limit: a text of 2000000 bytes is over the limit of 1048576",
            Some(8),
        ),
    ] {
        let (asked, how, at) = run_of("sums", "", does);
        assert_eq!(
            asked.last(),
            Some(&format!(r#"say text="tidy {tidy}""#)),
            "{what}"
        );
        assert_eq!((how.as_str(), at), (end, line), "{what}");
    }
    // The action around it goes on, and uses it again.
    let (asked, how, _) = run_of("around", "", fails);
    assert_eq!(how, "done null");
    let once = ["echo value=[1]", "echo value=[2]", r#"say text="tidy 3 1""#];
    let mut all = Vec::new();
    for left in ["1", "0"] {
        all.extend(once.map(str::to_owned));
        all.push(format!(r#"say text="else it broke {left}""#));
    }
    assert_eq!(asked, all);
    // The calls of the place are spent in the loop: nothing but what was put off is done.
    let (asked, how, at) = run_of("around", r#", "calls": 2"#, gives);
    assert_eq!(
        asked,
        ["echo value=[1]", "echo value=[2]", r#"say text="tidy 6 2""#]
    );
    assert_eq!(how, "failed limit: the run passed the limit of 2 calls");
    assert_eq!(at, Some(8));
}

/// What a use gave is counted where it is changed as in a run that does each step alone: the
/// places of the loop hold nothing longer than its names do.
#[test]
fn a_loop_that_waits_for_its_host_copies_no_more() {
    let source = r#"
action main() {
  let kept = range(100)
  for n in range(20) {
    echo kept as got
    set got += [n]
    set kept += [len(got)]
  }
  for part in [range(300), range(300)] {
    echo part as got
    set got[0] = 7
    set kept = got
  }
  set kept[1] = 8
  let left = 3
  while left > 0 {
    set left = left - 1
    echo kept as kept_too
    set kept[left] = len(kept_too)
  }
  for n in [1, 2] {
    big 0 lists=n as given
    set given[0][0] = n
    set kept[0] = len(given[n - 1])
  }
  return sum(kept)
}
"#;
    let loaded = loaded(source, "");
    let of = |run: Option<Run>| {
        let (mut run, mut desk) = (run.expect("`main`"), Desk::default());
        let begun = run.go(None, &mut desk, &Ahead(0));
        let how = desk.goes_on(&mut run, begun);
        (how, desk.asked, run.units(), run.calls())
    };
    let by_reference = of(loaded.start_by_reference("main", Record::default()));
    let alone = of(loaded.start_alone("main", Record::default()));
    assert_eq!(alone, by_reference);
    assert!(alone.0.starts_with("done "), "{}", alone.0);
}

/// The instructions of a row count together, and a run that has reached a limit does what it put
/// off all the same. So what that reads is as the text has it at the step that reached the
/// limit: a `set` behind that step has not been done.
#[test]
fn a_deferred_step_after_a_limit_reads_what_was_set_before_it() {
    let source = |begins: &str, later: &str, steps: &str| {
        format!("action main() {{\n  let x = {begins}\n  defer {{ {later} }}\n  {steps}\n}}\n")
    };
    // What `x` begins as, what is put off, and the `set`.
    let sets = [
        ("0", "echo x", "set x = 1"),
        ("0", "echo x", "set x = i"),
        ("0", "echo x", "set x = i * 7 + 1"),
        ("0", "echo x", "set x += 3"),
        ("0", "echo x", "set x += i"),
        ("0", "echo x", "set x += len(text(i))"),
        ("false", "echo x", "set x = i % 2 == 0"),
        ("[0]", "echo x", "set x = [i]"),
        ("[0]", "echo x[0]", "set x[0] = i"),
        ("[0]", "echo x[0]", "set x[0] += i"),
        ("[0]", "echo len(x)", "set x += [i]"),
        ("\"\"", "echo x", "set x = text(i)"),
        ("\"\"", "echo x", "set x += \"a\""),
        ("{n: 0}", "echo x.n", "set x.n = i"),
        ("none", "echo x", "set x = i"),
        ("0", "echo x + 1", "set x = i + 1"),
        ("[0]", "set x[0] = 1\n echo 1", "set x = none"),
        (
            "0",
            "for n in range(2) { if n == 1 { echo x } }",
            "set x = 1",
        ),
    ];
    let loops = [
        "for i in range(6) { let more = i * 2 + 3\n SET }",
        "for i in range(6) { let more = i * 2 + 3\n SET\n echo 0 }",
        "for i in range(6) { echo 0\n let more = i * 2 + 3\n if more > 5 { SET } }",
        "let i = 0\n while i < 6 { set i += 1\n SET }",
        "let i = 4\n let more = i * 2 + 3\n SET\n echo more",
    ];
    let mut limited = 0;
    for (begins, later, set) in sets {
        for steps in loops {
            let source = source(begins, later, &steps.replace("SET", set));
            for units in 1..90 {
                let loaded = loaded(&source, &format!(", \"units\": {units}"));
                let of = |run: Option<Run>| {
                    let (mut run, mut desk) = (run.expect("`main`"), Desk::default());
                    let begun = run.go(None, &mut desk, &Ahead(0));
                    let how = desk.goes_on(&mut run, begun);
                    (desk.asked, how)
                };
                let by_reference = of(loaded.start_by_reference("main", Record::default()));
                let alone = of(loaded.start_alone("main", Record::default()));
                assert_eq!(alone, by_reference, "{units} units\n{source}");
                limited += usize::from(alone.1.starts_with("failed limit") && !alone.0.is_empty());
            }
        }
    }
    assert!(limited > 2_000, "{limited}");
}

/// Only a `set` of a name that a deferred step reads counts by itself for that.
#[test]
fn a_set_that_no_deferred_step_reads_counts_with_what_follows() {
    let rows = |defers: &str| {
        let steps = "for i in range(6) { let more = i * 2\n set x = more\n set x += i }";
        let source = format!(
            "action main() {{\n  let x = 0\n  let y = 0\n  {defers}\n  {steps}\n  echo x + y\n}}\n"
        );
        let rows = loaded(&source, "").rows();
        rows.lines().filter(|line| line.contains(" Count ")).count()
    };
    let without = rows("defer { echo 0 }");
    assert_eq!(rows("defer { echo y }"), without);
    assert_eq!(rows("defer { echo x }"), without + 2);
    assert_eq!(
        rows("defer { if y > 0 { echo y\n echo [x] } }"),
        without + 2
    );
}

/// What a use in a loop is given is held to the parameters of the action at each turn, where
/// that is not known ahead.
#[test]
fn a_loop_that_waits_for_its_host_looks_at_what_it_gives() {
    let source = r#"
action main(all: list) {
  for n in all {
    flaky key="k" times=n
  }
}
"#;
    let all = Value::list(vec![Value::Int(0), Value::Int(0), Value::text("no")]);
    let ran = ran(source, "main", &[("all", all)]);
    let once = "flaky key=\"k\" times=0";
    assert_eq!(ran.asked, [once, once]);
    assert!(ran.how.starts_with("failed bad_arguments: "), "{}", ran.how);
    assert_eq!(ran.calls, 2);
}

/// A host that ends a run twice in the middle of the same `defer` has ended it
/// once: the run awaits the call of its deferred step still, and does that `defer`
/// to its end.
#[test]
fn a_run_that_is_ended_twice_in_a_defer_does_that_defer_to_its_end() {
    let source = r#"
action tidies() {
  defer { say "outer" }
  defer {
    say "first"
    say "second"
  }
  echo 1
}
"#;
    let loaded = loaded(source, "");
    let mut desk = Desk::default();
    let mut run = loaded
        .start("tidies", Record::default())
        .expect("the action");
    let zone = Ahead(0);
    let mut needs = run.go(None, &mut desk, &zone);
    let reply = loop {
        let reply = desk.answer(needs).expect("the run goes on");
        if desk
            .asked
            .last()
            .is_some_and(|asked| asked == r#"say text="first""#)
        {
            break reply;
        }
        desk.gives(reply.0);
        needs = run.go(Some(reply), &mut desk, &zone);
    };
    for _ in 0..2 {
        desk.asked.push("end".to_owned());
        assert!(matches!(run.end(&mut desk, &zone), Needs::Answers));
    }
    let needs = run.go(Some(reply), &mut desk, &zone);
    let how = desk.goes_on(&mut run, needs);
    assert_eq!(
        desk.asked.join("; "),
        r#"echo value=1; say text="first"; end; end; say text="second"; say text="outer""#
    );
    assert_eq!(how, "stopped");
}

/// A call for each element side by side that stands in a `defer` is a part of that
/// `defer`: a host that ends the run while its uses go on has each of them done to
/// its end, and the `defer` goes on after the call.
#[test]
fn uses_side_by_side_in_a_defer_are_done_to_their_end_where_the_run_is_ended() {
    let source = r#"
action _helps(x: int) {
  say f"tidy {x}"
  say f"more {x}"
}
action side() {
  defer { say "outer" }
  defer {
    _helps x each x in [1, 2] concurrent 2
    say "after"
  }
  echo 0
}
"#;
    let loaded = loaded(source, ", \"parallel\": 8");
    let mut desk = Desk::default();
    let mut run = loaded.start("side", Record::default()).expect("the action");
    let begun = run.go(None, &mut desk, &Ahead(0));
    // The host ends the run once it has given one answer: both uses of the
    // `defer` await their first call then.
    let (how, _) = overlaps_until(&mut desk, &mut run, begun, First::Asked, Some(1));
    assert_eq!(how, "stopped");
    assert_eq!(
        desk.asked,
        [
            "echo value=0",
            "-> echo value=0",
            r#"say text="tidy 1""#,
            r#"say text="tidy 2""#,
            "end",
            r#"-> say text="tidy 1""#,
            r#"say text="more 1""#,
            r#"-> say text="tidy 2""#,
            r#"say text="more 2""#,
            r#"-> say text="more 1""#,
            r#"-> say text="more 2""#,
            r#"say text="after""#,
            r#"-> say text="after""#,
            r#"say text="outer""#,
            r#"-> say text="outer""#,
        ]
    );
}

/// Of uses side by side, the one that is in the middle of deferred steps when the
/// host ends the run does that `defer` to its end, and the others leave their
/// blocks at once.
#[test]
fn a_use_beside_others_that_is_ended_in_a_defer_does_that_defer_to_its_end() {
    let source = r#"
action _helps(x: int) {
  defer {
    say f"tidy {x}"
    say f"more {x}"
  }
  echo x
}
action side() {
  defer { say "outer" }
  _helps x each x in [1, 2] concurrent 2
  say "never"
}
"#;
    let loaded = loaded(source, ", \"parallel\": 8");
    let mut desk = Desk::default();
    let mut run = loaded.start("side", Record::default()).expect("the action");
    let begun = run.go(None, &mut desk, &Ahead(0));
    // The host ends the run once it has given one answer: the first use is in its
    // `defer` then, and the second awaits its `echo`.
    let (how, _) = overlaps_until(&mut desk, &mut run, begun, First::Asked, Some(1));
    assert_eq!(how, "stopped");
    assert_eq!(
        desk.asked,
        [
            "echo value=1",
            "echo value=2",
            "-> echo value=1",
            r#"say text="tidy 1""#,
            "end",
            r#"say text="tidy 2""#,
            r#"-> say text="tidy 1""#,
            r#"say text="more 1""#,
            r#"-> say text="tidy 2""#,
            r#"say text="more 2""#,
            r#"-> say text="more 1""#,
            r#"-> say text="more 2""#,
            r#"say text="outer""#,
            r#"-> say text="outer""#,
        ]
    );
}

#[test]
fn a_host_that_answers_what_was_not_asked() {
    let source = r#"
action asks() {
  defer { say "tidy" }
  echo 1 as a
  say "never"
}
"#;
    let loaded = loaded(source, "");
    let zone = Ahead(0);
    let begin = |desk: &mut Desk| {
        let mut run = loaded.start("asks", Record::default()).expect("the action");
        let first = run.go(None, desk, &zone);
        let Needs::Call { id, .. } = first else {
            panic!("{first:?}")
        };
        (run, id)
    };
    // Another number, and an answer of another sort: the run fails, and its deferred
    // steps are done.
    let replies = [
        |id: u32| (id + 1, Reply::Gave(Value::None)),
        |id: u32| (id, Reply::Go),
    ];
    for reply in replies {
        let mut desk = Desk::default();
        let (mut run, id) = begin(&mut desk);
        let next = run.go(Some(reply(id)), &mut desk, &zone);
        assert_eq!(
            desk.goes_on(&mut run, next),
            "failed refused: the host answered what the run did not ask"
        );
        assert_eq!(desk.asked, [r#"say text="tidy""#]);
    }
    // Without an answer, a run that waits for one says so, and is as it was.
    let mut desk = Desk::default();
    let (mut run, id) = begin(&mut desk);
    for _ in 0..2 {
        let waits = run.go(None, &mut desk, &zone);
        assert!(matches!(waits, Needs::Answers), "{waits:?}");
    }
    let next = run.go(Some((id, Reply::Gave(Value::Int(1)))), &mut desk, &zone);
    assert_eq!(desk.goes_on(&mut run, next), "done null");
    assert_eq!(desk.asked, [r#"say text="never""#, r#"say text="tidy""#]);
    // An answer before anything was asked.
    let mut desk = Desk::default();
    let mut run = loaded.start("asks", Record::default()).expect("the action");
    let next = run.go(Some((0, Reply::Go)), &mut desk, &zone);
    assert_eq!(
        desk.goes_on(&mut run, next),
        "failed refused: the host answered what the run did not ask"
    );
}

#[test]
fn a_function_with_steps() {
    let source = r#"
fn total(xs) {
  let sum = 0
  for x in xs where x > 0 { set sum += x }
  return sum
}
fn first_big(xs, least: int = 4) {
  for x in xs {
    if x >= least { return x }
  }
  fail {code: "none_big", message: "no element is big"}
}
fn factorial(n) {
  if n <= 1 { return 1 }
  return n * factorial(n - 1)
}
fn nothing() { let a = 1 }
fn collatz(n) {
  let at = n
  let steps = 0
  while at != 1 {
    set at = if at % 2 == 0 then int(at / 2) else 3 * at + 1
    set steps += 1
  }
  return steps
}
fn spin() { while true { let a = 1 } }
let a = total([1, -2, 3])
let b = first_big([1, 5, 9])
let c = first_big([1, 5, 9], least=6)
let d = first_big([1])
let e = factorial(10)
let f = nothing()
let g = collatz(27)
let h = spin()
action uses() { say f"{total([1, 2])} {factorial(5)}" }
"#;
    let loaded = loaded(source, ", \"units\": 100000");
    let mut desk = Desk::default();
    let mut computed = |name: &str| {
        let computed = loaded.compute(name, &mut desk, &Ahead(0)).expect("a `let`");
        match computed.value {
            Ok(value) => written(&value),
            Err(failure) => format!("failed {}", failure.code.as_str()),
        }
    };
    let rows = [
        ("a", "4"),
        ("b", "5"),
        ("c", "9"),
        ("d", "failed none_big"),
        ("e", "3628800"),
        ("f", "null"),
        ("g", "111"),
        ("h", "failed limit"),
    ];
    for (name, wanted) in rows {
        assert_eq!(computed(name), wanted, "{name}");
    }
    let uses = ran_at(source, ", \"units\": 100000", "uses", &[]);
    assert_ran(&uses, &[r#"say text="3 120""#], "done null");
}

#[test]
fn a_tenth_of_few_calls_is_one() {
    let source = r#"
action many() {
  defer { say "tidy 1" }
  defer { say "tidy 2" }
  for x in range(100) { say text(x) }
}
"#;
    let few = ran_at(source, ", \"calls\": 5", "many", &[]);
    assert_eq!(few.how, "failed limit: the run passed the limit of 5 calls");
    assert_eq!(few.asked.len(), 6);
    assert_eq!(few.asked[5], r#"say text="tidy 2""#);
}

#[test]
fn a_wait_of_no_time_begins_no_new_count() {
    let source = r#"
action zero() {
  for x in range(50) {
    let a = [y for y in range(50)]
    wait 0s
  }
}
action less() {
  for x in range(50) {
    let a = [y for y in range(50)]
    wait 1s - 2s
  }
}
action tries() {
  for x in range(50) {
    let a = [y for y in range(50)]
    boom "busy" retry 1 wait 0s else pass
  }
}
action polls() {
  for x in range(50) {
    let a = [y for y in range(50)]
    wait until false up to 0s else pass
  }
}
action sleeps() {
  for x in range(50) {
    let a = [y for y in range(50)]
    wait 1ms
  }
}
"#;
    let limits = ", \"units\": 200";
    for action in ["zero", "less", "tries", "polls"] {
        let ran = ran_at(source, limits, action, &[]);
        assert_eq!(
            ran.how, "failed limit: the work passed the limit of 200 units",
            "{action}"
        );
        // The host was asked all the same, and had its turn.
        assert!(!ran.asked.is_empty(), "{action}");
    }
    assert_eq!(ran_at(source, limits, "sleeps", &[]).how, "done null");
}

#[test]
fn no_file_makes_a_limit() {
    let source = r#"
action forged() {
  boom "busy" else { fail {code: "limit", message: "rate limit"} }
}
action takes() {
  forged else { say f"took {failed.code}" }
  say "after"
}
action of_the_host() {
  boom "limit" retry 2 else pass
  say "never"
}
"#;
    // A `fail` with the code `limit` is no limit, and is taken as any failure.
    assert_ran(
        &ran(source, "takes", &[]),
        &[
            r#"boom code="busy""#,
            r#"say text="took wrong_kind""#,
            r#"say text="after""#,
        ],
        "done null",
    );
    // A host gives `limit` for a limit of the language, and nothing takes that.
    assert_ran(
        &ran(source, "of_the_host", &[]),
        &[r#"boom code="limit""#],
        "failed limit: boom",
    );
}

#[test]
fn what_a_host_hands_over_is_held_to_the_limits() {
    let source = r#"
action large() {
  big 2000000 as t else pass
  say "never"
}
action large_failure() {
  big 2000000 fails=true else pass
  say "never"
}
action lists() {
  big 0 lists=200 as all
  return len(all)
}
action named(t) { say "never" }
"#;
    // A text of more than 1 MiB, as what an action gave and as what its failure
    // carries.
    for action in ["large", "large_failure"] {
        let ran = ran(source, action, &[]);
        assert_eq!(ran.asked.len(), 1, "{action}");
        assert!(
            ran.how.starts_with("failed limit: a text of 2000000 bytes"),
            "{action}: {}",
            ran.how
        );
    }
    // What an action gave counts as what made it: 200 lists of 1,000 elements.
    let lists = ran(source, "lists", &[]);
    assert_eq!(lists.how, "done 200");
    assert!(lists.units > 200_000, "{}", lists.units);
    let lists = ran_at(source, ", \"units\": 100000", "lists", &[]);
    assert_eq!(
        lists.how,
        "failed limit: the work passed the limit of 100000 units"
    );
    // And so do the arguments of the action that a host begins.
    let long = [("t", Value::text("x".repeat(2_000_000)))];
    let named = ran(source, "named", &long);
    assert_ran(
        &named,
        &[],
        "failed limit: a text of 2000000 bytes is over the limit of 1048576",
    );
}

#[test]
fn what_is_put_off_uses_no_action_that_waits_or_stops() {
    let source = r#"
action _quit() { stop }
action _sleep() { wait 1h }
action _nap() { _sleep }
action _poll() { wait until ticks > 3 up to 1m }
action _again() { boom "x" retry 2 wait 1s }
action _read() { for line in lines { say line } }
action _fine() {
  defer { say "inner" }
  if ticks > 100 { return 1 }
  boom "x" retry 2
  fail "no"
}
action main() {
  defer { _quit }
  defer { _sleep }
  defer { _nap }
  defer { _poll }
  defer { _again }
  defer { _read }
  defer { _fine else pass }
  _sleep
}
"#;
    let ends = "and what is put off does its calls and nothing else";
    let wanted = [
        format!("15 not_here the action `_quit` has a `stop`, {ends}"),
        format!("16 not_here the action `_sleep` has a `wait`, {ends}"),
        format!("17 not_here the action `_nap` reaches `_sleep`, which has a `wait`, {ends}"),
        format!("18 not_here the action `_poll` has a `wait until`, {ends}"),
        format!("19 not_here the action `_again` has a `retry` with a `wait`, {ends}"),
        format!("20 not_here the action `_read` has a `for` over a stream, {ends}"),
    ];
    assert_eq!(refused(source), wanted);
}

#[test]
fn a_duration_is_no_int() {
    let source = r#"
action typed(n: int) { say f"{n}" }
action passes() { typed 5s }
action less() { typed -5s }
action given(n: int = 5s) { say "x" }
"#;
    let found = refused(source);
    assert_eq!(found.len(), 3, "{found:#?}");
    assert_eq!(
        found[..2],
        [
            "3 bad_arguments `n` of `typed` takes an int, and this is a duration",
            "4 bad_arguments `n` of `typed` takes an int, and this is a duration",
        ]
    );
    assert!(found[2].starts_with("5 bad_arguments "), "{}", found[2]);
    let timed = "action timed(d: duration = 5s) { wait d }";
    assert_ran(&ran(timed, "timed", &[]), &["wait 5000ms"], "done null");
    // A host has its arguments from JSON, which has no durations: a number is seconds.
    for seconds in [Value::Int(90), Value::num(90.0).unwrap()] {
        let given = ran(timed, "timed", &[("d", seconds)]);
        assert_ran(&given, &["wait 90000ms"], "done null");
    }
}

#[test]
fn a_head_tells_a_number_from_a_duration_and_a_text_from_a_time() {
    let source = r#"
fn next(x: num) = x + 1
fn loud(s: text) = upper(s)
fn year(t: time) = t.year
fn twice(d: duration) = d * 2
action main() {
  say f"{next(5m)}"
  say f"{loud("a")}"
  say f"{year("2026-12-24T00:00:00Z")}"
  say f"{twice(5)}"
  say f"{next(2.5)} {year(time.parse("2026-12-24T00:00:00Z"))} {twice(90s)}"
}
action untyped(limit = 5m) { say limit }
"#;
    assert_eq!(
        refused(source),
        [
            "7 bad_arguments `x` of `next` takes a number, and this is a duration",
            "9 bad_arguments `t` of `year` takes a time, and this is a text",
            "10 bad_arguments `d` of `twice` takes a duration, and this is an int",
            "13 bad_arguments `limit` is a text, since the head names no type for it, and is given a duration on line 13",
        ]
    );
    // What a function of the language gives is known as well, once the rest holds.
    let loud = "fn loud(s: text) = upper(s)\naction a() { say loud(time.parse(\"2026-12-24T00:00:00Z\")) }";
    assert_eq!(
        refused(loud),
        ["2 bad_arguments `s` of `loud` takes a text, and this is a time"]
    );
    let moment = "action at(t: time) { say f\"{t.year}\" }";
    let given = ran(moment, "at", &[("t", Value::text("2026-12-24T00:00:00Z"))]);
    assert_ran(&given, &["say text=\"2026\""], "done null");
    let given = ran(moment, "at", &[("t", Value::text("soon"))]);
    assert!(
        given.how.contains("takes a time, and this is a text"),
        "{}",
        given.how
    );
}

/// A host has its arguments from JSON, which has no times, no durations and no bytes. What
/// stands in its place is read by the type at any depth, and one that is there already stays.
#[test]
fn an_argument_of_a_host_is_read_by_its_type_at_any_depth() {
    let source = r#"
record event { at: time, took: duration = 1s, key: bytes = x"", kids: [event1] = [], extra: any = none }
record event1 { all: [duration], keys: [bytes] }
action one(e: event, more: [event] = []) {
  say f"{e.at.year} {e.took} {hex.encode(e.key)} {kind(e.extra)} {len(more)}"
  if e.kids { say f"{e.kids[0].all[1]} {hex.encode(e.kids[0].keys[0])}" }
}
action several(times: [time], keys: [bytes] = [x"01"]) {
  say json.text([[t.year for t in times], [hex.encode(k) for k in keys]])
}
"#;
    let parsed_by = |name: &str, text: &str| {
        let parse = function_named(name).expect("the function");
        let mut work = Work::new(None, Limits::default());
        let read = parse.call(&[Value::text(text)], None, &Ahead(0), &mut work);
        read.unwrap_or_else(|failure| panic!("{text}: {failure}"))
    };
    let parsed = |text: &str| parsed_by("json.parse", text);
    let event = r#"{"at": "2026-12-24T00:00:00Z", "took": 2.5, "key": "AP8=", "extra": "2026-12-24T00:00:00Z",
        "kids": [{"all": [1, 90], "keys": ["AQ=="], "none": 1}]}"#;
    let given = ran(source, "one", &[("e", parsed(event))]);
    assert_ran(
        &given,
        &[
            "say text=\"2026 2500ms 00ff text 0\"",
            "say text=\"90s 01\"",
        ],
        "done null",
    );
    let times = r#"["2026-12-24T00:00:00Z", "2025-12-24T00:00:00Z"]"#;
    let given = ran(source, "several", &[("times", parsed(times))]);
    assert_ran(
        &given,
        &[r#"say text="[[2026, 2025], [\"01\"]]""#],
        "done null",
    );

    // What is of the kind already is not read, and what fits nothing fails with its place.
    let mut event = Record::default();
    event.set("at".into(), parsed_by("time.parse", "1970-01-01T00:00:00Z"));
    let keys = parsed_by("base64.decode", "AQ==");
    event.set("key".into(), keys);
    let given = ran(source, "one", &[("e", Value::Record(event))]);
    assert_eq!(given.asked, ["say text=\"1970 1s 01 none 0\""]);
    for (name, text, wanted) in [
        (
            "e",
            r#"{"at": "soon"}"#,
            "`e` of `one`: `at` is a text, and takes a time",
        ),
        (
            "e",
            r#"{"at": "2026-12-24T00:00:00Z", "kids": [{"all": [], "keys": ["?"]}]}"#,
            "`e` of `one`: `kids[0].keys[0]` is a text, and takes bytes",
        ),
        ("e", "{}", "`e` of `one` needs the field `at`"),
    ] {
        let given = ran(source, "one", &[(name, parsed(text))]);
        assert!(given.how.contains(wanted), "{}", given.how);
        assert!(!given.how.contains("JSON has no"), "{}", given.how);
    }
}

const LIB: &str = r#"
let limit = 3
let _own = 10
fn double(n, by: int = limit - 1) = n * by
fn sum(xs) {
  let total = _own
  for x in xs { set total += x }
  return total
}
action greet(name, loud: bool = false) {
  defer { say f"bye {name}" }
  say (if loud then upper(name) else name)
  _twice name as both
  return both
}
action _twice(t) { return t + t }
action waits() { wait 1s }
action naps() { waits }
"#;

const BASE: &str = "let n = 4\nfn plus(a) = a + n\n";

/// What a run of an action asked and how it ended, in a file that uses others.
fn ran_with(files: &[(&str, &str)], source: &str, action: &str) -> (Vec<String>, String) {
    let loaded = load("main.cotl", source, &place(""), &mut Folder(files))
        .unwrap_or_else(|findings| panic!("{source}\n{findings:#?}"));
    let mut run = loaded.start(action, Record::default()).expect("the action");
    let mut desk = Desk::default();
    let first = run.go(None, &mut desk, &Ahead(0));
    let how = desk.goes_on(&mut run, first);
    (desk.asked, how)
}

/// What the steps of a run compute where a use begins: the number of a `retry`, and the
/// value after `=` of a parameter that a use leaves out, or the host that begins the
/// action. Each has a row, in the file of the run and in one that it uses.
#[test]
fn what_a_use_begins_with_is_computed() {
    let lib = r#"
let unit = 3
fn more(n) = n + unit

action load(key: text, most: int = more(1 + 1), tags: list = [f"t{n}" for n in [1, 2]]) {
  say f"{key} {most} {join(tags, '+')}"
}
"#;
    let source = r#"
use "lib.cotl" as lib

action _own(a: text, b: int = 2 * 4) { say f"{a} {b}" }

action main(tries: int = 1 + 2, name: text = f"n{1 + 1}") {
  flaky "a" times=2 retry (tries - 1) as got
  say f"{got} {name}"
  lib.load "x"
  lib.load "y" most=1
  _own "z"
  _own f"{n}" each n in [1, 2] concurrent 2
}
"#;
    let (asked, how) = ran_with(&[("lib.cotl", lib)], source, "main");
    assert_eq!(
        asked,
        [
            "flaky key=\"a\" times=2",
            "flaky key=\"a\" times=2",
            "flaky key=\"a\" times=2",
            "say text=\"ok:a n2\"",
            "say text=\"x 5 t1+t2\"",
            "say text=\"y 1 t1+t2\"",
            "say text=\"z 8\"",
            "say text=\"1 8\"",
            "say text=\"2 8\"",
        ]
    );
    assert_eq!(how, "done null");
}

#[test]
fn what_a_used_file_gives_is_run() {
    let source = r#"
use "lib.cotl" as lib
let twice = lib.double(lib.limit)
let total = lib.sum([1, 2, lib.limit])
action main() {
  lib.greet "ann" as got
  say f"{got} {lib.double(5, by=3)} {twice} {total}"
  lib.greet "bo" loud=true
  return lib.limit
}
"#;
    let (asked, how) = ran_with(&[("lib.cotl", LIB)], source, "main");
    // The value after `=` of a parameter, and an own name of the used file, are
    // computed among the names of that file.
    assert_eq!(
        asked,
        [
            r#"say text="ann""#,
            r#"say text="bye ann""#,
            r#"say text="annann 15 6 16""#,
            r#"say text="BO""#,
            r#"say text="bye bo""#,
        ]
    );
    assert_eq!(how, "done 3");
}

#[test]
fn files_that_use_files() {
    // One file that two use has one form, and each names it by its own name.
    let files = [
        (
            "a.cotl",
            "use \"base.cotl\" as base\nfn a(x) = base.plus(x) * 2\n",
        ),
        (
            "b.cotl",
            "use \"base.cotl\" as other\nlet n = 100\nfn b(x) = other.plus(x) + n\n",
        ),
        ("base.cotl", BASE),
    ];
    let source = r#"
use "a.cotl" as a
use "b.cotl" as b
let n = 1000
action main() { return [a.a(1), b.b(1), n] }
"#;
    let (asked, how) = ran_with(&files, source, "main");
    assert_eq!(asked, [""; 0]);
    assert_eq!(how, "done [10, 105, 1000]");
}

#[test]
fn what_is_put_off_uses_no_action_of_a_used_file_that_waits() {
    let files = [("lib.cotl", LIB)];
    let source = r#"
use "lib.cotl" as lib
action _mine() { lib.naps }
action main() {
  defer { lib.waits }
  defer { lib.naps }
  defer { _mine }
  defer { lib.greet "x" }
}
"#;
    let Err(findings) = load("main.cotl", source, &place(""), &mut Folder(&files)) else {
        panic!("the file is loaded")
    };
    let errors: Vec<String> = findings
        .iter()
        .filter(|found| found.level == Level::Error)
        .map(|found| format!("{} {}", found.start.line, found.message))
        .collect();
    let ends = "and what is put off does its calls and nothing else";
    assert_eq!(
        errors,
        [
            format!("5 the action `lib.waits` has or reaches a `wait`, {ends}"),
            format!("6 the action `lib.naps` has or reaches a `wait`, {ends}"),
            format!("7 the action `_mine` has a `wait`, {ends}"),
        ]
    );
}

#[test]
fn a_for_over_a_stream() {
    let source = r#"
action reads() {
  for line in lines { say line }
  say "odd"
  for n in numbers(5) where n % 2 == 1 take 2 { say text(n) }
  say "break"
  for n in numbers(3) {
    if n == 2 { break }
  }
  say "nested"
  for a in numbers(2) {
    for b in numbers(2) { say f"{a}{b}" }
  }
  say "none"
  for n in numbers(0) { say "never" }
  for n in numbers(3) take 0 { say "never" }
  say "end"
}
action fails() {
  for n in numbers(3) { boom "gone" }
}
action returns() {
  for n in numbers(3) {
    defer { say "tidy" }
    return n
  }
}
action breaks() {
  for x in broken { say text(x) }
  say "never"
}
"#;
    let say = |text: &str| format!("say text=\"{text}\"");
    let reads: Vec<String> = [
        "open s1 lines()",
        "next s1",
        &say("a"),
        "next s1",
        &say("b"),
        "next s1",
        &say("c"),
        "next s1",
        &say("odd"),
        "open s2 numbers(5)",
        "next s2",
        &say("1"),
        "next s2",
        "next s2",
        &say("3"),
        // The steps were done for two elements: the stream is let go.
        "close s2",
        &say("break"),
        "open s3 numbers(3)",
        "next s3",
        "next s3",
        "close s3",
        &say("nested"),
        "open s4 numbers(2)",
        "next s4",
        "open s5 numbers(2)",
        "next s5",
        &say("11"),
        "next s5",
        &say("12"),
        "next s5",
        "next s4",
        "open s6 numbers(2)",
        "next s6",
        &say("21"),
        "next s6",
        &say("22"),
        "next s6",
        "next s4",
        &say("none"),
        "open s7 numbers(0)",
        "next s7",
        // With `take 0` the stream never begins.
        &say("end"),
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    let ran_reads = ran(source, "reads", &[]);
    assert_eq!(ran_reads.asked, reads);
    assert_eq!(ran_reads.how, "done null");
    // A stream is let go before the run says how it ended.
    assert_ran(
        &ran(source, "fails", &[]),
        &[
            "open s1 numbers(3)",
            "next s1",
            r#"boom code="gone""#,
            "close s1",
        ],
        "failed gone: boom",
    );
    assert_ran(
        &ran(source, "returns", &[]),
        &[
            "open s1 numbers(3)",
            "next s1",
            r#"say text="tidy""#,
            "close s1",
        ],
        "done 1",
    );
    // A stream that fails is over, and the step has failed.
    assert_ran(
        &ran(source, "breaks", &[]),
        &["open s1 broken()", "next s1", r#"say text="1""#, "next s1"],
        "failed broken_pipe: broken",
    );
}

#[test]
fn a_stream_and_a_host_that_ends_or_misleads() {
    let source = r#"
action long() {
  defer { say "tidy" }
  for line in lines { wait 1h }
}
"#;
    let loaded = loaded(source, "");
    let zone = Ahead(0);
    // The host ends the run while a stream is open: it is asked to let the stream go.
    let mut desk = Desk::default();
    let mut run = loaded.start("long", Record::default()).expect("the action");
    let first = run.go(None, &mut desk, &zone);
    let reply = desk.answer(first).expect("the first element");
    let waits = run.go(Some(reply), &mut desk, &zone);
    assert!(matches!(waits, Needs::Wait { .. }), "{waits:?}");
    let ended = run.end(&mut desk, &zone);
    assert_eq!(desk.goes_on(&mut run, ended), "stopped");
    assert_eq!(
        desk.asked,
        [
            "open s1 lines()",
            "next s1",
            "close s1",
            r#"say text="tidy""#
        ]
    );
    // An answer to what was not asked: the stream is let go, and the run has failed.
    let mut desk = Desk::default();
    let mut run = loaded.start("long", Record::default()).expect("the action");
    let first = run.go(None, &mut desk, &zone);
    let (id, _) = desk.answer(first).expect("the first element");
    let next = run.go(Some((id + 7, Reply::Ended)), &mut desk, &zone);
    assert_eq!(
        desk.goes_on(&mut run, next),
        "failed refused: the host answered what the run did not ask"
    );
    assert_eq!(
        desk.asked,
        [
            "open s1 lines()",
            "next s1",
            "close s1",
            r#"say text="tidy""#
        ]
    );
}

#[test]
fn uses_that_go_on_beside_one_another() {
    let source = r#"
action all(most: int = 2) {
  echo n * 10 each n in [1, 2, 3, 4, 5] concurrent most as got
  return got
}
action some() {
  echo n each n in range(10) where n % 2 == 1 take 3 concurrent 2 as got
  return got
}
action empty() {
  echo n each n in [] concurrent 2 as got
  return got
}
"#;
    let wide = ", \"parallel\": 8";
    // Two go on at a time, and the next begins when one ends.
    let (ran, most) = overlapped(source, wide, "all", &[], First::Asked);
    assert_ran(
        &ran,
        &[
            "echo value=10",
            "echo value=20",
            "-> echo value=10",
            "echo value=30",
            "-> echo value=20",
            "echo value=40",
            "-> echo value=30",
            "echo value=50",
            "-> echo value=40",
            "-> echo value=50",
        ],
        "done [10, 20, 30, 40, 50]",
    );
    assert_eq!((most, ran.calls), (2, 5));
    // What the uses gave is in the order of the elements, however the answers come.
    let (ran, most) = overlapped(source, wide, "all", &[], First::Latest);
    assert_ran(
        &ran,
        &[
            "echo value=10",
            "echo value=20",
            "-> echo value=20",
            "echo value=30",
            "-> echo value=30",
            "echo value=40",
            "-> echo value=40",
            "echo value=50",
            "-> echo value=50",
            "-> echo value=10",
        ],
        "done [10, 20, 30, 40, 50]",
    );
    assert_eq!(most, 2);
    // The place lets one use go on at a time where it says nothing, and no more than
    // it says where it does.
    let (ran, most) = overlapped(source, "", "all", &[], First::Asked);
    assert_eq!((ran.how.as_str(), most), ("done [10, 20, 30, 40, 50]", 1));
    let many = [("most", Value::Int(100))];
    let narrow = ", \"parallel\": 3";
    let (ran, most) = overlapped(source, narrow, "all", &many, First::Latest);
    assert_eq!((ran.how.as_str(), most), ("done [10, 20, 30, 40, 50]", 3));
    let (ran, most) = overlapped(source, wide, "all", &many, First::Latest);
    assert_eq!((ran.how.as_str(), most), ("done [10, 20, 30, 40, 50]", 5));
    // A host that answers each thing before it goes on sees the uses follow one
    // another.
    assert_ran(
        &ran_at(source, wide, "all", &[]),
        &[
            "echo value=10",
            "echo value=20",
            "echo value=30",
            "echo value=40",
            "echo value=50",
        ],
        "done [10, 20, 30, 40, 50]",
    );
    // `where` and `take` are as without `concurrent`.
    let (ran, most) = overlapped(source, wide, "some", &[], First::Latest);
    assert_ran(
        &ran,
        &[
            "echo value=1",
            "echo value=3",
            "-> echo value=3",
            "echo value=5",
            "-> echo value=5",
            "-> echo value=1",
        ],
        "done [1, 3, 5]",
    );
    assert_eq!(most, 2);
    let (ran, _) = overlapped(source, wide, "empty", &[], First::Asked);
    assert_ran(&ran, &[], "done []");
}

/// A use beside others that fails at once is tried again as often as the call says: a try takes
/// no room that the one before it still has.
#[test]
fn a_use_beside_others_has_as_many_tries_as_it_is_given() {
    let source = r#"
action _fails(n: int) { fail f"no {n}" }
action all(each: int) {
  _fails n retry 20_000 each n in [1, 2] concurrent each else { say failed.message }
}
"#;
    for most in [1, 2] {
        let most = [("each", Value::Int(most))];
        let ran = ran_at(source, ", \"parallel\": 8", "all", &most);
        assert_ran(&ran, &[r#"say text="no 1""#], "done null");
        // Three units for each of the 20,001 tries.
        assert_eq!(ran.units, 60_010);
    }
    // A use that fails once its host has answered is tried again as well, whether it is that of
    // an action of a pack or one of the file.
    let source = r#"
action _takes(key: text, times: int) {
  flaky key times=times as got
  return got
}
action of_pack() { flaky f"p{x}" times=x retry 2 each x in [1, 2] concurrent 2 as all
  return all
}
action of_file() { _takes f"f{x}" times=x retry 2 each x in [1, 2] concurrent 2 as all
  return all
}
"#;
    for (action, key) in [("of_pack", 'p'), ("of_file", 'f')] {
        let ran = ran_at(source, ", \"parallel\": 8", action, &[]);
        let tries = [1, 1, 2, 2, 2].map(|x| format!(r#"flaky key="{key}{x}" times={x}"#));
        let gave = format!(r#"done ["ok:{key}1", "ok:{key}2"]"#);
        assert_ran(&ran, &tries.each_ref().map(String::as_str), &gave);
    }
}

#[test]
fn a_parallel_that_is_no_number_of_uses() {
    let source = r#"
action few(most: int) {
  echo n each n in [1, 2] concurrent most as got else { say failed.code }
  return got
}
fn same(value) = value
action text_of() { echo n each n in [1, 2] concurrent same("2") }
action no_list() {
  echo n each n in same(7) concurrent 2 as got else { say failed.code }
  echo n each n in same(7) as got else { say failed.code }
  echo n each n in [1] take same("1") else { say failed.code }
}
"#;
    for most in [0, -3] {
        assert_ran(
            &ran(source, "few", &[("most", Value::Int(most))]),
            &[r#"say text="out_of_range""#],
            "done null",
        );
    }
    assert_eq!(
        ran(source, "text_of", &[]).how,
        "failed wrong_kind: `concurrent` takes an int, and this is a text"
    );
    // A list or a number that fails is the failure of the step.
    assert_ran(
        &ran(source, "no_list", &[]),
        &[
            r#"say text="wrong_kind""#,
            r#"say text="wrong_kind""#,
            r#"say text="wrong_kind""#,
        ],
        "done null",
    );
}

#[test]
fn a_use_beside_others_that_fails() {
    let source = r#"
action first() {
  boom f"e{x}" each x in [1, 2, 3] concurrent 3 as got else { say failed.code }
  say f"got {got ?? "nothing"}"
}
action no_more() {
  boom f"e{x}" each x in [1, 2, 3, 4, 5] concurrent 2
}
action again() {
  flaky f"k{x}" times=x retry 1 wait 1s * x each x in [0, 1, 2, 3] concurrent 3 as all else {
    say f"failed: {failed.message}"
  }
  return all
}
"#;
    let wide = ", \"parallel\": 8";
    // The step fails with the failure of the earliest element that failed, whichever
    // failed first.
    for order in [First::Asked, First::Latest] {
        let (ran, most) = overlapped(source, wide, "first", &[], order);
        assert_eq!(ran.how, "done null", "{order:?}");
        assert_eq!(
            ran.asked[6..],
            [
                r#"say text="e1""#,
                r#"-> say text="e1""#,
                r#"say text="got nothing""#,
                r#"-> say text="got nothing""#,
            ],
            "{order:?}"
        );
        assert_eq!(most, 3);
    }
    // When a use fails, no further use begins, and those that go on are awaited.
    let (ran, _) = overlapped(source, wide, "no_more", &[], First::Latest);
    assert_ran(
        &ran,
        &[
            r#"boom code="e1""#,
            r#"boom code="e2""#,
            r#"-> boom code="e2""#,
            r#"-> boom code="e1""#,
        ],
        "failed e1: boom",
    );
    // Each use is tried again by itself, and waits its own time.
    let (ran, most) = overlapped(source, wide, "again", &[], First::Asked);
    assert_ran(
        &ran,
        &[
            r#"flaky key="k0" times=0"#,
            r#"flaky key="k1" times=1"#,
            r#"flaky key="k2" times=2"#,
            r#"-> flaky key="k0" times=0"#,
            r#"flaky key="k3" times=3"#,
            r#"-> flaky key="k1" times=1"#,
            "wait 1000ms",
            r#"-> flaky key="k2" times=2"#,
            "wait 2000ms",
            r#"-> flaky key="k3" times=3"#,
            "wait 3000ms",
            "-> wait 1000ms",
            r#"flaky key="k1" times=1"#,
            "-> wait 2000ms",
            r#"flaky key="k2" times=2"#,
            "-> wait 3000ms",
            r#"flaky key="k3" times=3"#,
            r#"-> flaky key="k1" times=1"#,
            r#"-> flaky key="k2" times=2"#,
            r#"-> flaky key="k3" times=3"#,
            r#"say text="failed: `k2` is busy""#,
            r#"-> say text="failed: `k2` is busy""#,
        ],
        "done null",
    );
    assert_eq!((most, ran.calls), (3, 8));
}

#[test]
fn actions_of_the_file_beside_one_another() {
    let source = r#"
action build(name) {
  defer { say f"tidy {name}" }
  wait 1s
  echo name as got
  return upper(got)
}
action all() {
  build n each n in ["a", "b", "c"] concurrent 2 as got
  return got
}
action inner(name) {
  echo f"{name}{k}" each k in [1, 2, 3] concurrent 3 as got
  return got
}
action outer() {
  inner n each n in ["a", "b"] concurrent 2 as got
  return got
}
"#;
    let wide = ", \"parallel\": 8";
    // The steps of each use go on where its answer comes, and those of the others
    // wait their turns.
    let (ran, most) = overlapped(source, wide, "all", &[], First::Asked);
    assert_ran(
        &ran,
        &[
            "wait 1000ms",
            "wait 1000ms",
            "-> wait 1000ms",
            r#"echo value="a""#,
            "-> wait 1000ms",
            r#"echo value="b""#,
            r#"-> echo value="a""#,
            r#"say text="tidy a""#,
            r#"-> echo value="b""#,
            r#"say text="tidy b""#,
            r#"-> say text="tidy a""#,
            "wait 1000ms",
            r#"-> say text="tidy b""#,
            "-> wait 1000ms",
            r#"echo value="c""#,
            r#"-> echo value="c""#,
            r#"say text="tidy c""#,
            r#"-> say text="tidy c""#,
        ],
        r#"done ["A", "B", "C"]"#,
    );
    assert_eq!(most, 2);
    // A use that waits for a call beside inside it is not counted, and the place is
    // of all the calls of the run together.
    let two = ", \"parallel\": 2";
    let (ran, most) = overlapped(source, two, "outer", &[], First::Asked);
    assert_ran(
        &ran,
        &[
            r#"echo value="a1""#,
            r#"echo value="a2""#,
            r#"-> echo value="a1""#,
            r#"echo value="a3""#,
            r#"-> echo value="a2""#,
            r#"echo value="b1""#,
            r#"-> echo value="a3""#,
            r#"echo value="b2""#,
            r#"-> echo value="b1""#,
            r#"echo value="b3""#,
            r#"-> echo value="b2""#,
            r#"-> echo value="b3""#,
        ],
        r#"done [["a1", "a2", "a3"], ["b1", "b2", "b3"]]"#,
    );
    assert_eq!(most, 2);
    let (ran, most) = overlapped(source, wide, "outer", &[], First::Latest);
    assert_eq!(ran.how, r#"done [["a1", "a2", "a3"], ["b1", "b2", "b3"]]"#);
    assert_eq!(most, 6);
    // With one use at a time at the place, the call inside still has its turn.
    let (ran, most) = overlapped(source, "", "outer", &[], First::Asked);
    assert_eq!(ran.how, r#"done [["a1", "a2", "a3"], ["b1", "b2", "b3"]]"#);
    assert_eq!(most, 1);
}

#[test]
fn actions_of_another_file_beside_one_another() {
    let lib = r#"
fn tens(n: int) = n * 10
action both(a: int, b: int = tens(1)) {
  echo tens(a) + b as got
  return [a, b, got]
}
"#;
    // What each use is given, and whether it is made, is computed in this file, after
    // steps of the uses before it were done in the other.
    let source = r#"
use "lib.cotl" as lib
action main(n: int) {
  lib.both x + n b=max([x, n]) each x in [1, 2, 3, 4] where x + n != 4 concurrent 2 as got
  lib.both x * n b=min([x, n]) each x in [1, 2, 3] parallel 2 as more
  lib.both x - n each x in [5, 6, 7] take n concurrent n as last
  return [got, more, last, n + len(got)]
}
"#;
    let files = [("lib.cotl", lib)];
    for limits in ["", ", \"parallel\": 8"] {
        for first in [First::Asked, First::Latest] {
            let loaded = load("main.cotl", source, &place(limits), &mut Folder(&files))
                .unwrap_or_else(|findings| panic!("{findings:#?}"));
            let mut run = loaded
                .start("main", record(&[("n", Value::Int(2))]))
                .expect("the action");
            let mut desk = Desk::default();
            let begun = run.go(None, &mut desk, &Ahead(0));
            let (how, _) = overlaps(&mut desk, &mut run, begun, first);
            assert_eq!(
                how,
                "done [[[3, 2, 32], [5, 3, 53], [6, 4, 64]], [[2, 1, 21], [4, 2, 42], [6, 2, 62]], [[3, 10, 40], [4, 10, 50]], 5]"
            );
        }
    }
}

#[test]
fn a_use_beside_others_that_stops_the_run() {
    let source = r#"
action halts(name) {
  defer { say f"tidy {name}" }
  echo name
  if name == "b" { stop }
  return name
}
action stops() {
  defer { say "tidy all" }
  halts n each n in ["a", "b", "c", "d", "e"] concurrent 3 as got else { say "never" }
  say "never"
}
"#;
    let wide = ", \"parallel\": 8";
    let (ran, _) = overlapped(source, wide, "stops", &[], First::Asked);
    assert_ran(
        &ran,
        &[
            r#"echo value="a""#,
            r#"echo value="b""#,
            r#"echo value="c""#,
            r#"-> echo value="a""#,
            r#"say text="tidy a""#,
            r#"-> echo value="b""#,
            r#"say text="tidy b""#,
            r#"-> echo value="c""#,
            r#"say text="tidy c""#,
            // A use has stopped the run once its deferred steps are done: until
            // then the next use begins.
            r#"-> say text="tidy a""#,
            r#"echo value="d""#,
            // From then on no further use begins, and those that go on are awaited.
            r#"-> say text="tidy b""#,
            r#"-> say text="tidy c""#,
            r#"-> echo value="d""#,
            r#"say text="tidy d""#,
            r#"-> say text="tidy d""#,
            r#"say text="tidy all""#,
            r#"-> say text="tidy all""#,
        ],
        "done null",
    );
}

#[test]
fn uses_beside_one_another_and_a_host_that_ends_the_run() {
    let source = r#"
action job(name) {
  defer { say f"tidy {name}" }
  wait 1h
  say "never"
}
action many() {
  defer { say "tidy all" }
  job n each n in ["a", "b", "c"] concurrent 2
  say "never"
}
action plain() {
  defer { say "tidy" }
  echo n each n in [1, 2, 3] concurrent 3
  say "never"
}
"#;
    let loaded = loaded(source, ", \"parallel\": 8");
    let zone = Ahead(0);
    // Each use leaves its blocks with its deferred steps, and then the run those that
    // the call stands in.
    let mut desk = Desk::default();
    let mut run = loaded.start("many", Record::default()).expect("the action");
    for _ in 0..2 {
        let waits = run.go(None, &mut desk, &zone);
        assert!(matches!(waits, Needs::Wait { .. }), "{waits:?}");
    }
    let waits = run.go(None, &mut desk, &zone);
    assert!(matches!(waits, Needs::Answers), "{waits:?}");
    let ended = run.end(&mut desk, &zone);
    let (how, most) = overlaps(&mut desk, &mut run, ended, First::Latest);
    assert_eq!(how, "stopped");
    assert_eq!(
        desk.asked,
        [
            r#"say text="tidy a""#,
            r#"say text="tidy b""#,
            r#"-> say text="tidy b""#,
            r#"-> say text="tidy a""#,
            r#"say text="tidy all""#,
            r#"-> say text="tidy all""#,
        ]
    );
    assert_eq!(most, 2);
    // What the uses waited for is awaited no longer.
    let mut desk = Desk::default();
    let mut run = loaded
        .start("plain", Record::default())
        .expect("the action");
    for _ in 0..3 {
        let asks = run.go(None, &mut desk, &zone);
        assert!(matches!(asks, Needs::Call { .. }), "{asks:?}");
    }
    let ended = run.end(&mut desk, &zone);
    assert_eq!(desk.goes_on(&mut run, ended), "stopped");
    assert_eq!(desk.asked, [r#"say text="tidy""#]);
}

#[test]
fn uses_beside_one_another_at_a_limit() {
    let source = r#"
action spin(n: int) {
  defer { say f"tidy {n}" }
  echo n
  if n == 2 {
    while true { let x = 1 }
  }
  wait 1h
  say "never"
}
action spins() {
  defer { say "tidy all" }
  spin n each n in [1, 2, 3] concurrent 3 else { say "never" }
  say "never"
}
action many() {
  defer { say "tidy" }
  say text(x) each x in range(100) concurrent 4 else { say "never" }
}
action late() {
  defer { say f"tidy {x}" each x in [1, 2, 3] concurrent 2 }
  while true { let x = 1 }
}
"#;
    // One use reaches the limit of the units: the others fail with it where they go
    // on, each does its deferred steps, and the step fails with the limit.
    let units = ", \"units\": 1000, \"parallel\": 8";
    let (ran, _) = overlapped(source, units, "spins", &[], First::Asked);
    assert_ran(
        &ran,
        &[
            "echo value=1",
            "echo value=2",
            "echo value=3",
            "-> echo value=1",
            "wait 3600000ms",
            "-> echo value=2",
            r#"say text="tidy 2""#,
            "-> echo value=3",
            r#"say text="tidy 3""#,
            "-> wait 3600000ms",
            r#"say text="tidy 1""#,
            r#"-> say text="tidy 2""#,
            r#"-> say text="tidy 3""#,
            r#"-> say text="tidy 1""#,
            r#"say text="tidy all""#,
            r#"-> say text="tidy all""#,
        ],
        "failed limit: the work passed the limit of 1000 units",
    );
    // The calls of a run are those of all its uses together.
    let calls = ", \"calls\": 20, \"parallel\": 8";
    let (ran, most) = overlapped(source, calls, "many", &[], First::Asked);
    assert_eq!(
        ran.how,
        "failed limit: the run passed the limit of 20 calls"
    );
    assert_eq!((ran.calls, most), (21, 4));
    assert_eq!(ran.asked[ran.asked.len() - 2], r#"say text="tidy""#);
    // A call beside in what is put off has the tenth of the deferred steps.
    let (ran, most) = overlapped(source, units, "late", &[], First::Asked);
    assert_ran(
        &ran,
        &[
            r#"say text="tidy 1""#,
            r#"say text="tidy 2""#,
            r#"-> say text="tidy 1""#,
            r#"say text="tidy 3""#,
            r#"-> say text="tidy 2""#,
            r#"-> say text="tidy 3""#,
        ],
        "failed limit: the work passed the limit of 1000 units",
    );
    assert_eq!(most, 2);
}

#[test]
fn a_limit_stands_before_another_failure() {
    let source = r#"
action tidies() {
  defer {
    while true { let x = 1 }
  }
  boom "gone"
}
action takes() {
  tidies else { say "never" }
  say "never"
}
"#;
    // The use failed, and its deferred steps then reached the limit of the units: no
    // `else` takes that, so the run ends with it.
    let ran = ran_at(source, ", \"units\": 1000", "takes", &[]);
    assert_ran(
        &ran,
        &[r#"boom code="gone""#],
        "failed limit: the work passed the limit of 1000 units",
    );
}

#[test]
fn streams_in_uses_beside_one_another() {
    let source = r#"
action reads(most: int) {
  defer { say f"tidy {most}" }
  for n in numbers(most) {
    if n == 2 { break }
    echo n
  }
  return most
}
action all() {
  reads n each n in [1, 3] concurrent 2 as got
  return got
}
action long(most: int) {
  defer { say f"tidy {most}" }
  for n in numbers(most) { wait 1h }
}
action longs() {
  long n each n in [2, 3] concurrent 2
}
"#;
    let wide = ", \"parallel\": 8";
    // Each use has its own stream, and one that leaves its `for` early lets its
    // stream go before it ends.
    let (ran, _) = overlapped(source, wide, "all", &[], First::Asked);
    assert_ran(
        &ran,
        &[
            "open s1 numbers(1)",
            "next s1",
            "open s2 numbers(3)",
            "next s2",
            "-> next s1",
            "echo value=1",
            "-> next s2",
            "echo value=1",
            "-> echo value=1",
            "next s1",
            "-> echo value=1",
            "next s2",
            "-> next s1",
            r#"say text="tidy 1""#,
            "-> next s2",
            "close s2",
            r#"-> say text="tidy 1""#,
            "-> close s2",
            r#"say text="tidy 3""#,
            r#"-> say text="tidy 3""#,
        ],
        "done [1, 3]",
    );
    // The host ends the run: each use lets its stream go.
    let loaded = loaded(source, wide);
    let zone = Ahead(0);
    let mut desk = Desk::default();
    let mut run = loaded
        .start("longs", Record::default())
        .expect("the action");
    let begun = run.go(None, &mut desk, &zone);
    let mut needs = begun;
    // Both streams give their first elements, and both uses wait.
    for _ in 0..2 {
        let reply = desk.answer(needs).expect("the first element");
        let waits = run.go(Some(reply), &mut desk, &zone);
        assert!(matches!(waits, Needs::Wait { .. }), "{waits:?}");
        needs = run.go(None, &mut desk, &zone);
    }
    assert!(matches!(needs, Needs::Answers), "{needs:?}");
    desk.asked.clear();
    let ended = run.end(&mut desk, &zone);
    let (how, _) = overlaps(&mut desk, &mut run, ended, First::Asked);
    assert_eq!(how, "stopped");
    assert_eq!(
        desk.asked,
        [
            "close s1",
            "close s2",
            "-> close s1",
            r#"say text="tidy 2""#,
            "-> close s2",
            r#"say text="tidy 3""#,
            r#"-> say text="tidy 2""#,
            r#"-> say text="tidy 3""#,
        ]
    );
}

#[test]
fn calls_beside_inside_one_another_to_the_limit() {
    let source = r#"
action down(n: int) {
  if n == 0 { return [0] }
  down n - 1 each x in [1] concurrent 2 as got
  return [n] + got[0]
}
action deep(n: int) {
  down n as got
  return len(got)
}
"#;
    // As deep as actions of the file may stand inside one another, and one deeper.
    let (ran, most) = overlapped(source, "", "deep", &[("n", Value::Int(62))], First::Asked);
    assert_ran(&ran, &[], "done 63");
    assert_eq!(most, 0);
    let (ran, _) = overlapped(source, "", "deep", &[("n", Value::Int(63))], First::Asked);
    assert_eq!(
        ran.how,
        "failed limit: actions of the file stand more than 64 deep inside one another"
    );
}

#[test]
fn uses_beside_one_another_and_an_answer_to_what_was_not_asked() {
    let source = r#"
action job(name) {
  defer { say f"tidy {name}" }
  echo name
  say "never"
}
action all() {
  defer { say "tidy all" }
  job n each n in ["a", "b", "c"] concurrent 2 else { say f"else: {failed.code}" }
}
"#;
    let loaded = loaded(source, ", \"parallel\": 8");
    let zone = Ahead(0);
    let mut desk = Desk::default();
    let mut run = loaded.start("all", Record::default()).expect("the action");
    let first = run.go(None, &mut desk, &zone);
    let second = run.go(None, &mut desk, &zone);
    let (Needs::Call { id: a, .. }, Needs::Call { id: b, .. }) = (&first, &second) else {
        panic!("{first:?} {second:?}")
    };
    let (a, b) = (*a, *b);
    // An answer of another sort to what one use asked: that use has failed, and the
    // other goes on.
    let next = run.go(Some((a, Reply::Go)), &mut desk, &zone);
    let Needs::Call { id: tidy, .. } = next else {
        panic!("{next:?}")
    };
    // An answer that names nothing that was asked: the step has failed, and what
    // goes on is still awaited.
    let waits = run.go(Some((b + 40, Reply::Go)), &mut desk, &zone);
    assert!(matches!(waits, Needs::Answers), "{waits:?}");
    let waits = run.go(Some((tidy, Reply::Gave(Value::None))), &mut desk, &zone);
    assert!(matches!(waits, Needs::Answers), "{waits:?}");
    let next = run.go(Some((b, Reply::Gave(Value::None))), &mut desk, &zone);
    assert_eq!(
        desk.goes_on(&mut run, next),
        "failed refused: the host answered what the run did not ask"
    );
    assert_eq!(
        desk.asked,
        [
            r#"say text="never""#,
            r#"say text="tidy b""#,
            r#"say text="tidy all""#,
        ]
    );
}

#[test]
fn the_units_of_uses_beside_one_another() {
    let source = r#"
action build(name) {
  defer { say f"tidy {name}" }
  echo name as got
  return upper(got)
}
action beside() {
  build n each n in ["a", "b", "c", "d"] where n != "c" concurrent 3 as got
  return got
}
action after() {
  build n each n in ["a", "b", "c", "d"] where n != "c" as got
  return got
}
"#;
    let wide = ", \"parallel\": 8";
    // The same work is counted however the answers come, and one unit more than
    // without `concurrent`, which is its number.
    let after = ran_at(source, wide, "after", &[]);
    assert_eq!(after.how, r#"done ["A", "B", "D"]"#);
    let quiet = ran_at(source, wide, "beside", &[]);
    assert_eq!(quiet.how, after.how);
    assert_eq!((quiet.units, quiet.calls), (after.units, after.calls));
    for order in [First::Asked, First::Latest] {
        let (ran, most) = overlapped(source, wide, "beside", &[], order);
        assert_eq!(ran.how, after.how, "{order:?}");
        assert_eq!((ran.units, ran.calls), (after.units, after.calls));
        assert_eq!(most, 3);
    }
}

#[test]
fn answers_in_any_order_give_the_same_run() {
    let source = r#"
action leaf(name, k: int) {
  defer { say f"tidy {name}{k}" }
  flaky f"{name}{k}" times=k % 2 retry 1 wait 1s as got
  for n in numbers(k) {
    if n == 3 { break }
    echo f"{name}{k}.{n}"
  }
  return got
}
action branch(name) {
  leaf name k=k each k in [0, 1, 2, 3, 4] where k != 2 concurrent 3 as got
  return got
}
action tree() {
  branch n each n in ["a", "b", "c"] concurrent 2 as got
  return got
}
"#;
    let after = ran_at(source, "", "tree", &[]);
    assert_eq!(
        after.how,
        r#"done [["ok:a0", "ok:a1", "ok:a3", "ok:a4"], ["ok:b0", "ok:b1", "ok:b3", "ok:b4"], ["ok:c0", "ok:c1", "ok:c3", "ok:c4"]]"#
    );
    // What the run gives, its units and its calls are the same however the answers
    // come, and no more goes on at a time than the place and the calls let.
    for (limits, at_most) in [("", 1), (", \"parallel\": 2", 2), (", \"parallel\": 64", 6)] {
        for seed in 0..40 {
            let (ran, most) = overlapped(source, limits, "tree", &[], First::Mixed(seed));
            assert_eq!(ran.how, after.how, "{limits} {seed}");
            assert_eq!(
                (ran.units, ran.calls),
                (after.units, after.calls),
                "{limits} {seed}"
            );
            assert!(most <= at_most, "{limits} {seed}: {most}");
            // Every use did what it put off, once.
            let tidied = ran.asked.iter().filter(|line| line.starts_with("say"));
            assert_eq!(tidied.count(), 12, "{limits} {seed}");
        }
    }
    // At the limit of the calls the run ends with that limit in every order, with
    // everything that it asked answered, and with no more than a tenth beside it.
    for seed in 0..40 {
        let limits = ", \"calls\": 30, \"parallel\": 64";
        let (ran, _) = overlapped(source, limits, "tree", &[], First::Mixed(seed));
        assert_eq!(
            ran.how, "failed limit: the run passed the limit of 30 calls",
            "{seed}"
        );
        assert!((30..=33).contains(&ran.calls), "{seed}: {}", ran.calls);
    }
}

#[test]
fn a_host_that_ends_a_run_whose_use_has_failed() {
    let source = r#"
action job() {
  defer { say "tidy job" }
  boom "gone"
}
action caller() {
  defer { say "tidy caller" }
  job else { say "never: else" }
  say "never: after"
}
"#;
    let loaded = loaded(source, "");
    let zone = Ahead(0);
    let mut desk = Desk::default();
    let mut run = loaded
        .start("caller", Record::default())
        .expect("the action");
    let first = run.go(None, &mut desk, &zone);
    let reply = desk.answer(first).expect("the use of `boom`");
    let tidies = run.go(Some(reply), &mut desk, &zone);
    assert!(matches!(tidies, Needs::Call { .. }), "{tidies:?}");
    // The use has failed and does what it put off when the host ends the run: that
    // is done to its end, with the call that it awaits. Then every block is left,
    // no `else` takes the failure, and it is that of the run.
    let ended = run.end(&mut desk, &zone);
    assert!(matches!(ended, Needs::Answers), "{ended:?}");
    let reply = desk.answer(tidies).expect("the deferred step");
    let ended = run.go(Some(reply), &mut desk, &zone);
    assert_eq!(desk.goes_on(&mut run, ended), "failed gone: boom");
    assert_eq!(
        desk.asked,
        [
            r#"boom code="gone""#,
            r#"say text="tidy job""#,
            r#"say text="tidy caller""#
        ]
    );
}

#[test]
fn uses_beside_one_another_do_what_they_put_off_once() {
    let source = r#"
action leaf(name, k: int) {
  defer { say f"tidy {name}{k}" }
  echo f"begin {name}{k}"
  flaky f"{name}{k}" times=k % 2 retry 1 wait 1s as got
  if name == "b" and k == 3 { boom "gone" }
  return got
}
action branch(name) {
  defer { say f"tidy {name}" }
  echo f"begin {name}"
  leaf name k=k each k in [0, 1, 2, 3, 4] concurrent 3 as got
  return got
}
action tree() {
  branch n each n in ["a", "b", "c"] concurrent 2 as got else { say f"else {failed.code}" }
  return got
}
"#;
    // Each use that began has done what it put off, once.
    fn tidied(asked: &[String], what: &str) {
        let named = |before: &str| {
            let mut names: Vec<&str> = asked
                .iter()
                .filter_map(|line| line.strip_prefix(before))
                .collect();
            names.sort_unstable();
            names
        };
        assert_eq!(
            named(r#"echo value="begin "#),
            named(r#"say text="tidy "#),
            "{what}: {asked:#?}"
        );
    }
    let wide = ", \"parallel\": 64";
    for seed in 0..60 {
        // One use fails: the step fails with its failure in every order.
        let (ran, _) = overlapped(source, wide, "tree", &[], First::Mixed(seed));
        assert_eq!(ran.how, "done null", "{seed}");
        assert!(ran.asked.contains(&r#"say text="else gone""#.to_owned()));
        tidied(&ran.asked, &format!("{seed}"));
        // The host ends the run after any number of answers.
        let loaded = loaded(source, wide);
        let mut run = loaded.start("tree", Record::default()).expect("the action");
        let mut desk = Desk::default();
        let begun = run.go(None, &mut desk, &Ahead(0));
        let after = Some(seed as usize % 30);
        let (how, _) = overlaps_until(&mut desk, &mut run, begun, First::Mixed(seed), after);
        let ways = ["stopped", "done null", "failed gone: boom"];
        assert!(ways.contains(&how.as_str()), "{seed}: {how}");
        tidied(&desk.asked, &format!("{seed}, ended"));
        // After the host ended the run, nothing but deferred steps is asked.
        let end = desk.asked.iter().position(|line| line == "end");
        for line in &desk.asked[end.map_or(desk.asked.len(), |end| end + 1)..] {
            let line = line.strip_prefix("-> ").unwrap_or(line);
            assert!(line.starts_with(r#"say text="tidy "#), "{seed}: {line}");
        }
    }
}

#[test]
fn an_answer_that_comes_after_a_limit_takes_nothing() {
    let source = r#"
action spin(n: int) {
  echo n
  while true { let x = 1 }
}
action bigs(n: int) {
  big 4000 each y in [1] concurrent 1 as got
  return len(got)
}
action work(n: int) {
  if n == 1 { spin n } else { bigs n }
}
action main() {
  defer { say "tidy" }
  work n each n in [1, 2] concurrent 2
}
"#;
    // One use reaches the limit of the units while an action of the other is with
    // the host. What that action gives then is given up: it takes nothing of the tenth
    // of the deferred steps, and its size is no second limit.
    let limits = ", \"units\": 100, \"parallel\": 4";
    let (ran, _) = overlapped(source, limits, "main", &[], First::Asked);
    assert_ran(
        &ran,
        &[
            "echo value=1",
            "big bytes=4000",
            "-> echo value=1",
            "-> big bytes=4000",
            r#"say text="tidy""#,
            r#"-> say text="tidy""#,
        ],
        "failed limit: the work passed the limit of 100 units",
    );
    // The same where the answer is a failure with a long message.
    let failing = source.replace("big 4000 for", "big 4000 fails=true for");
    let (ran, _) = overlapped(&failing, limits, "main", &[], First::Asked);
    assert_eq!(
        ran.how,
        "failed limit: the work passed the limit of 100 units"
    );
    assert_eq!(ran.asked[ran.asked.len() - 2], r#"say text="tidy""#);
}

#[test]
fn a_run_that_is_done_and_still_lets_a_stream_go() {
    let source = r#"
action first() {
  for n in numbers(3) {
    echo n
    return "first"
  }
}
action fails() {
  for n in numbers(3) { boom "gone" }
}
action goes_on() {
  for n in numbers(3) take 1 { echo n }
  return "after"
}
"#;
    let loaded = loaded(source, "");
    let zone = Ahead(0);
    // The steps are done, and the stream that the `for` left is still to be let go.
    let begin_at = |action: &str, desk: &mut Desk| {
        let mut run = loaded.start(action, Record::default()).expect("the action");
        let mut needs = run.go(None, desk, &zone);
        loop {
            if let Needs::Close { id, .. } = needs {
                return (run, id);
            }
            let reply = desk
                .answer(needs)
                .expect("an element, and the use of an action");
            desk.gives(reply.0);
            needs = run.go(Some(reply), desk, &zone);
        }
    };
    let begin = |desk: &mut Desk| begin_at("first", desk);
    let mut desk = Desk::default();
    let (mut run, id) = begin(&mut desk);
    let done = run.go(Some((id, Reply::Go)), &mut desk, &zone);
    assert_eq!(how(&done), r#"done "first""#);
    // An answer to what was not asked, or of another sort, fails the run there as
    // anywhere.
    for reply in [(1000, Reply::Go), (0, Reply::Gave(Value::None))] {
        let mut desk = Desk::default();
        let (mut run, id) = begin(&mut desk);
        let reply = (id + reply.0, reply.1);
        let failed = run.go(Some(reply), &mut desk, &zone);
        assert_eq!(
            how(&failed),
            "failed refused: the host answered what the run did not ask"
        );
    }
    // A run that its host ends before it said that it was done is stopped, as one
    // that still had a step to do.
    for action in ["first", "goes_on"] {
        let mut desk = Desk::default();
        let (mut run, _) = begin_at(action, &mut desk);
        let ended = run.end(&mut desk, &zone);
        assert_eq!(how(&ended), "stopped", "{action}");
        let after = run.go(None, &mut desk, &zone);
        assert!(how(&after).starts_with("failed refused: "), "{after:?}");
    }
    // One that had failed has failed, whatever its host does then.
    let mut desk = Desk::default();
    let (mut run, _) = begin_at("fails", &mut desk);
    assert_eq!(how(&run.end(&mut desk, &zone)), "failed gone: boom");
    let mut desk = Desk::default();
    let (mut run, id) = begin_at("fails", &mut desk);
    let misled = run.go(Some((id + 1, Reply::Go)), &mut desk, &zone);
    assert_eq!(how(&misled), "failed gone: boom");
}

#[test]
fn a_value_after_the_equals_sign_of_a_parameter_is_held_to_its_type() {
    let source = r#"
let word = "x"
fn same(value) = value
action typed(n: int = len(word), t: int = same(word)) { return n + t }
action uses() {
  typed t=2 as two
  typed as got else { say failed.code }
  return [two, got]
}
"#;
    // A value whose kind is not known ahead is checked where it is used.
    assert_ran(
        &ran(source, "uses", &[]),
        &[r#"say text="bad_arguments""#],
        "done [3, null]",
    );
    let begun = ran(source, "typed", &[]);
    assert!(
        begun.how.starts_with("failed bad_arguments: "),
        "{}",
        begun.how
    );
    assert!(begun.how.contains("`t` of `typed`"), "{}", begun.how);
    assert_eq!(ran(source, "typed", &[("t", Value::Int(5))]).how, "done 6");
}

#[test]
fn the_heads_of_a_file_are_read_by_the_grammar_alone() {
    // The steps name what no place has: the heads are read all the same.
    let source = r#"# Says it.
# Twice.
action greet(name, times: int = 2, how: "fast" | "slow" = "fast") {
  nothing.known text=name
}

action _own() {
  say "x"
}

fn double(n) = n * 2

action last() {
  greet "x"
}
"#;
    let heads = action_heads(source, &place("")).expect("the heads");
    let names: Vec<(&str, u32)> = heads
        .iter()
        .map(|(head, line)| (head.name.as_str(), *line))
        .collect();
    assert_eq!(names, [("greet", 3), ("last", 13)]);
    assert_eq!(heads[0].0.description, ["Says it.", "Twice."]);
    let params = heads[0].0.params.iter();
    let params: Vec<(&str, String, Option<&str>)> = params
        .map(|param| (&*param.name, param.kind.written(), param.default.as_deref()))
        .collect();
    assert_eq!(
        params,
        [
            ("name", "text".to_owned(), None),
            ("times", "int".to_owned(), Some("2")),
            ("how", r#""fast" | "slow""#.to_owned(), Some(r#""fast""#)),
        ]
    );
    // They are the heads that the file has once it is loaded.
    let fine = "# One.\naction a(n: int = 1) {\n  say \"x\"\n}\n\naction _b() {\n  a\n}\n";
    let by_grammar = action_heads(fine, &place("")).expect("the heads");
    let by_grammar: Vec<_> = by_grammar.into_iter().map(|(head, _)| head).collect();
    let of_file = loaded(fine, "");
    assert_eq!(by_grammar, of_file.heads().cloned().collect::<Vec<_>>());
    // A text that the grammar refuses gives what is found in it.
    let refused = action_heads("action a( {\n  say \"x\"\n}\n", &place("")).expect_err("no head");
    assert_eq!(refused[0].code.as_str(), "syntax");
    assert_eq!(refused[0].start.line, 1);
    // The line is that of the name, wherever the head begins.
    let apart = action_heads("action\n  far() {\n  say \"x\"\n}\n", &place(""));
    let apart: Vec<u32> = apart
        .expect("the heads")
        .iter()
        .map(|(_, line)| *line)
        .collect();
    assert_eq!(apart, [2]);
    // A text over what the place lets a file be is not read.
    let short = place(", \"limits\": {\"file\": 16}");
    let over = action_heads(fine, &short).expect_err("a file over the limit");
    assert_eq!(over[0].message, "the file is over the limit of 16 bytes");
}

/// How often a name still finds the one that is nearest to it, which ends the work: about
/// how much of it is left, to the work of one question.
fn left(nearest: &mut Nearest) -> usize {
    let names: Vec<String> = (0..200).map(|at| format!("name_{at:04}")).collect();
    let mut asked = 0;
    while !nearest
        .to("nmae_0001", names.iter().map(String::as_str))
        .is_empty()
    {
        asked += 1;
    }
    asked
}

#[test]
fn the_work_for_nearest_names_is_one_for_the_files_that_share_it() {
    // So many names, and so many that are nothing, that they take more than one question
    // of `left`.
    let names: String = (0..200)
        .map(|at| format!("fn word_{at:03}(x) = x\n"))
        .collect();
    let wrong = "  sai wrod_001(1)\n".repeat(20);
    let source = &format!("{names}action a() {{\n{wrong}}}\n");
    let host = place("");
    // A text that is read alone has the work of its own.
    let alone = load("a.cotl", source, &host, &mut NoFiles).expect_err("no such action");
    assert_eq!(alone[0].nearest, ["say"]);
    // A host that reads many files gives them one amount: each takes from it
    // what it spent.
    let whole = left(&mut Nearest::new());
    let mut near = Nearest::new();
    let first = load_with("a.cotl", source, &host, &mut NoFiles, &mut near);
    assert_eq!(first.expect_err("no such action")[0].nearest, ["say"]);
    assert!(left(&mut near) < whole);
    // Where nothing is left the finding has no nearest names, and is told.
    let second = load_with("a.cotl", source, &host, &mut NoFiles, &mut near);
    let second = second.expect_err("no such action");
    assert_eq!(second[0].code.as_str(), "no_action");
    assert_eq!(second[0].nearest, [] as [&str; 0]);
    assert_eq!(left(&mut near), 0);
    // A text in which every name is one spends nothing, and neither does a file
    // that it takes in.
    let files: &[(&str, &str)] = &[("lib.cotl", "action hello() {\n  say \"x\"\n}\n")];
    let fine = "use \"lib.cotl\" as lib\n\naction a() {\n  lib.hello\n}\n";
    let mut near = Nearest::new();
    load_with("a.cotl", fine, &host, &mut Folder(files), &mut near)
        .unwrap_or_else(|findings| panic!("{findings:#?}"));
    assert_eq!(left(&mut near), whole);
    // The work that a file which is taken in spends is of the same amount.
    let hello = format!("{names}action hello() {{\n{wrong}}}\n");
    let files: &[(&str, &str)] = &[("lib.cotl", &hello)];
    let mut near = Nearest::new();
    let third = load_with("a.cotl", fine, &host, &mut Folder(files), &mut near);
    assert!(third.is_err());
    assert!(left(&mut near) < whole);
}

#[test]
fn the_pieces_of_a_file_are_what_stands_in_each() {
    let files: &[(&str, &str)] = &[("lib.cotl", "action hello(text) {\n  say text\n}\n")];
    let source = r#"use "lib.cotl" as lib

let greeting = shout("hi")

fn shout(text) = upper(text)

action a() {
  _b
  say greeting
  _b
}

action _b() {
  lib.hello "x"
  echo 1
  echo 2
}

action c() {
  a
}
"#;
    let host = place("");
    let loaded = load("main.cotl", source, &host, &mut Folder(files))
        .unwrap_or_else(|findings| panic!("{findings:#?}"));
    let pieces = loaded.pieces(&host);
    let shown: Vec<String> = pieces
        .iter()
        .map(|piece| {
            let uses: Vec<String> = piece
                .uses
                .iter()
                .map(|used| format!("{}@{}", used.name, used.line))
                .collect();
            format!(
                "{}{} uses [{}] and {:?}",
                piece.action.as_deref().unwrap_or("-"),
                if piece.given { " given" } else { "" },
                uses.join(", "),
                piece.pieces
            )
        })
        .collect();
    // The actions that the file gives stand first, and each of the others once,
    // in the order in which it was reached. What stands in one is not said again
    // of the one that uses it.
    assert_eq!(
        shown,
        [
            "a given uses [say@9] and [2, 3]",
            "c given uses [] and [0]",
            "_b uses [echo@15, echo@16] and [4]",
            "- uses [] and [5]",
            "hello uses [say@2] and []",
            "- uses [] and []",
        ]
    );
    // So the list is as long as the text, where the file is a row of actions that
    // each use the next: what each does in all would be the row times its length.
    let mut row = String::new();
    for at in 0..2_000 {
        row.push_str(&format!(
            "action a{at}() {{\n  echo {at}\n  a{}\n}}\n",
            at + 1
        ));
    }
    row.push_str("action a2000() {\n  echo 0\n}\n");
    let loaded = load("row.cotl", &row, &host, &mut NoFiles).expect("the row");
    let pieces = loaded.pieces(&host);
    assert_eq!(pieces.len(), 2_001);
    let uses: usize = pieces.iter().map(|piece| piece.uses.len()).sum();
    assert_eq!(uses, 2_001);
}

/// A host with one pack of two actions: `say`, which does nothing outside the file, where
/// `with_say` holds, and `run`, which starts something.
fn host_of_two(with_say: bool) -> Host {
    let say = r#"{"name": "say", "main": "text", "effect": [], "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}},"#;
    let run = r#"{"name": "run", "main": "text", "effect": ["starts"], "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}"#;
    let pack = format!(
        "{{\"pack\": \"two\", \"actions\": [{}{run}]}}",
        if with_say { say } else { "" }
    );
    let place = r#"{"place": "run", "level": 3, "packs": ["two"]}"#;
    let packs = vec![Pack::from_json(&pack).expect("the pack")];
    Host::new(Place::from_json(place).expect("the place"), packs).expect("the host")
}

#[test]
fn what_stands_in_the_else_of_a_step_is_gone_through_whatever_its_action_is() {
    let source = "action a() {\n  say \"x\" else {\n    run \"make\"\n  }\n}\n";
    let host = host_of_two(true);
    let loaded = load("main.cotl", source, &host, &mut NoFiles)
        .unwrap_or_else(|findings| panic!("{findings:#?}"));
    // `say` is not listed, and what its `else` does is listed all the same.
    let effects = loaded.effects(&host).expect("a list");
    let listed: Vec<String> = effects
        .iter()
        .map(|effect| format!("{}@{} in {}", effect.name, effect.line, effect.within))
        .collect();
    assert_eq!(listed, ["run@3 in a"]);
    let uses = |host: &Host| {
        let pieces = loaded.pieces(host);
        let uses = pieces[0].uses.iter();
        uses.map(|used| format!("{}@{}", used.name, used.line))
            .collect::<Vec<_>>()
    };
    assert_eq!(uses(&host), ["say@2", "run@3"]);
    // A host that has the action no more, as one whose other file gave it: a run
    // fails at the step and does its `else`.
    assert_eq!(uses(&host_of_two(false)), ["run@3"]);
}

#[test]
fn a_value_that_is_written_whole_is_read_and_not_computed() {
    let read = |text: &str| cotl_core::read_literal(text).map(|value| value.written());
    for (text, value) in [
        ("\"a\"", "\"a\""),
        ("1", "1"),
        ("-1", "-1"),
        ("-0.5", "-0.5"),
        ("true", "true"),
        ("none", "none"),
        ("[]", "[]"),
        ("[1, [\"a\", {b: -2}]]", "[1, [\"a\", {b: -2}]]"),
        ("{}", "{}"),
        ("5s", "5s"),
        ("-5s", "-5s"),
    ] {
        assert_eq!(read(text).as_deref(), Some(value), "{text}");
    }
    // What is computed is not: a use of a function, an operation, a name, a text
    // with a value in it, and a `-` before what is no number.
    for text in [
        "1 + 1",
        "len([1])",
        "range(0, 3)",
        "[1, 1 + 1]",
        "{a: len([])}",
        "program",
        "f\"{1}\"",
        "-\"a\"",
        "--1",
        "",
        "1 2",
        "1\nlet b = 2",
    ] {
        assert_eq!(read(text), None, "{text}");
    }
    // The time follows the text: this value would take a hundred thousand lists
    // of as many elements each.
    let far = "len([len([y for y in range(0, 100000)]) for x in range(0, 100000)])";
    assert_eq!(read(far), None);
}

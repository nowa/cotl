//! Uses of a call with `parallel` in other threads at a place that limits the units and the
//! calls of a run: they have together what the place gives the run, and the run comes to what
//! it comes to with its uses in turns.

use std::cell::RefCell;
use std::fmt::Write as _;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use cotl_core::{
    Act, Ahead, Facts, Fallible, Files, Host, Loaded, Needs, Pack, Place, Record, Reply, Run, Sent,
    SentFailure, UseApart, UseError, Used, Value, load,
};

const PACK: &str = r#"{
  "pack": "desk",
  "facts": [{"name": "turn", "type": {"type": "integer"}}],
  "actions": [
    {"name": "say", "main": "text",
     "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}},
    {"name": "look", "main": "text",
     "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}
  ]
}"#;

/// The same actions, of a pack whose events come from a source.
const OUTSIDE: &str = r#"{
  "pack": "outside",
  "actions": [
    {"name": "outside.ask", "main": "text",
     "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}
  ]
}"#;

struct NoFiles;

impl Files for NoFiles {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Err(format!("no file `{path}`").into())
    }
}

/// The limits of a place: its units and its calls.
type Limits = (Option<u64>, Option<u64>);

fn loaded(source: &str, (units, calls): Limits) -> Loaded {
    let mut limits = String::new();
    if let Some(units) = units {
        let _ = write!(limits, ", \"units\": {units}");
    }
    if let Some(calls) = calls {
        let _ = write!(limits, ", \"calls\": {calls}");
    }
    let place = format!(
        "{{\"place\": \"run\", \"level\": 3, \"packs\": [\"desk\", \"outside\"], \"parallel\": 64{limits}}}"
    );
    let outside = Pack::from_json(OUTSIDE).expect("the pack");
    let place = Place::from_json(&place).expect("the place");
    let place = cotl_core::tools::with_source(place, &outside);
    let packs = vec![Pack::from_json(PACK).expect("the pack"), outside];
    let host = Host::new(place, packs).expect("the host");
    load("purse.cotl", source, &host, &mut NoFiles).unwrap_or_else(|findings| {
        let said = |found: &cotl_core::Finding| format!("{}: {}", found.start.line, found.message);
        let said: Vec<String> = findings.iter().map(said).collect();
        panic!("{source}\n{said:#?}")
    })
}

/// What the runs said, which those of one host share. It does `look` at once.
#[derive(Clone, Default)]
struct Desk(Rc<RefCell<Vec<String>>>);

impl Facts for Desk {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        panic!("no fact `{name}`")
    }

    fn act(&mut self, act: &Act<'_>) -> Option<Fallible<Value>> {
        (act.action() == "look").then(|| Ok(self.does(&act.args())))
    }
}

impl Desk {
    fn does(&self, args: &Record) -> Value {
        let text = args.get_str("text").cloned().unwrap_or_default();
        let mut line = String::new();
        cotl_core::tools::ops::write(&text, &mut line);
        self.0.borrow_mut().push(line);
        Value::list(vec![text])
    }
}

/// How a run ended, and what it counted.
#[derive(Debug, Clone, PartialEq)]
struct Came {
    how: String,
    said: Vec<String>,
    units: u64,
    calls: u64,
    spent: (u64, u64),
}

fn came(ended: &Needs, desk: &Desk, run: &Run) -> Came {
    let how = match ended {
        Needs::Done(value) => {
            let mut written = String::from("done ");
            cotl_core::tools::ops::write(value, &mut written);
            written
        }
        Needs::Failed(failure) => {
            let mut written = format!("failed {}: {} ", failure.code.as_str(), failure.message);
            cotl_core::tools::ops::write(&failure.result, &mut written);
            written
        }
        Needs::Stopped => "stopped".to_owned(),
        other => panic!("the run has not ended: {other:?}"),
    };
    let mut said = desk.0.take();
    said.sort();
    let spent = run.spent();
    Came {
        how,
        said,
        units: run.units(),
        calls: run.calls(),
        spent: (spent.units, spent.calls),
    }
}

/// The run with its uses in turns.
fn in_turns(source: &str, limits: Limits) -> Came {
    let loaded = loaded(source, limits);
    let (mut desk, zone) = (Desk::default(), Ahead(0));
    let mut run = loaded.start("main", Record::default()).expect("main");
    let mut needs = run.go(None, &mut desk, &zone);
    loop {
        needs = match needs {
            Needs::Call { id, args, .. } => {
                let gave = desk.does(&args);
                run.go(Some((id, Reply::Gave(gave))), &mut desk, &zone)
            }
            Needs::Wait { id, .. } => run.go(Some((id, Reply::Go)), &mut desk, &zone),
            Needs::Use { .. } => panic!("the run was not told that its host does uses"),
            ended => return came(&ended, &desk, &run),
        };
    }
}

/// Numbers that are the same each time.
struct Dice(u64);

impl Dice {
    fn below(&mut self, most: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % most.max(1)
    }
}

/// A use that the host has begun, and the answer that it is to have next.
struct Open {
    id: u32,
    run: Run,
    next: Option<(u32, Reply)>,
}

/// The run with its uses apart, at most so many at a time. Whenever something can go on, the
/// dice say what does: so the uses come to their calls and to their ends in any order.
fn apart(source: &str, limits: Limits, most: u32, dice: &mut Dice) -> (Came, usize) {
    let loaded = loaded(source, limits);
    let (mut desk, zone) = (Desk::default(), Ahead(0));
    let mut run = loaded.start("main", Record::default()).expect("main");
    run.apart_within_limits(most);
    let mut open: Vec<Open> = Vec::new();
    let mut handed = 0;
    let mut needs = run.go(None, &mut desk, &zone);
    loop {
        needs = match needs {
            Needs::Call { id, args, .. } => {
                let gave = desk.does(&args);
                run.go(Some((id, Reply::Gave(gave))), &mut desk, &zone)
            }
            Needs::Wait { id, .. } => run.go(Some((id, Reply::Go)), &mut desk, &zone),
            Needs::Use { id, of, .. } => {
                handed += 1;
                let mut run_of_use = loaded.start_apart(of).expect("the action of the use");
                // A host may say it of each of its runs. A use hands out none for that.
                run_of_use.apart_within_limits(most);
                open.push(Open {
                    id,
                    run: run_of_use,
                    next: None,
                });
                run.go(None, &mut desk, &zone)
            }
            Needs::Answers => {
                assert!(!open.is_empty(), "the run waits, and nothing is open");
                let (at, reply) = loop {
                    let at = dice.below(open.len() as u64) as usize;
                    let one = &mut open[at];
                    match one.run.go(one.next.take(), &mut desk, &zone) {
                        Needs::Call { id, args, .. } => {
                            one.next = Some((id, Reply::Gave(desk.does(&args))));
                        }
                        ended => break (at, reply_of(&one.run, ended)),
                    }
                };
                let id = open.remove(at).id;
                run.go(Some((id, reply)), &mut desk, &zone)
            }
            ended => {
                assert!(open.is_empty(), "the run ended with uses open");
                return (came(&ended, &desk, &run), handed);
            }
        };
    }
}

/// What a use that has ended answers. What goes over is written out, as it is between two
/// threads.
fn reply_of(run: &Run, ended: Needs) -> Reply {
    match ended {
        Needs::Done(_) if run.has_stopped() => Reply::Stopped,
        Needs::Done(value) => Reply::Gave(Sent::of(&value).into_value()),
        Needs::Failed(failure) => Reply::Failed(SentFailure::of(&failure).into_failure()),
        Needs::Stopped => Reply::Ended,
        other => panic!("a use that is apart came to {other:?}"),
    }
}

/// A step of an action, which has an int `n`, a record `r` and bytes `b`, and builds `xs` and
/// `t`.
fn step(dice: &mut Dice, text: &mut String, at: usize) {
    let some = dice.below(40);
    let _ = match dice.below(12) {
        0 => writeln!(text, "  for k in range({some}) {{ set sum += k * n }}"),
        1 => writeln!(text, "  set xs += [n, {some}]"),
        2 => writeln!(text, "  set t += \"some more text of it\""),
        3 => writeln!(text, "  set own.a += [{some}]"),
        4 => writeln!(text, "  say f\"{{n}} {some}\""),
        5 => writeln!(
            text,
            "  look f\"{{n}} {some}\" as seen{at}\n  set xs += [len(seen{at})]"
        ),
        6 => writeln!(
            text,
            "  inner k each k in range({}) parallel 2 as got{at}\n  set xs += got{at}",
            some % 4
        ),
        7 => writeln!(text, "  set parts += [slice(b, {some}, 90)]"),
        8 => writeln!(text, "  defer {{ say f\"bye {{n}}\" }}"),
        9 => writeln!(
            text,
            "  let held{at} = r.a\n  set own.b = held{at} + [{some}]"
        ),
        10 => writeln!(
            text,
            "  if n == {} {{ return {{xs: xs, own: own, parts: [b]}} }}",
            some % 9
        ),
        _ => writeln!(text, "  set own.c[0] += [sum]"),
    };
}

/// A file whose `main` hands records, texts and bytes to uses, and changes what they gave.
fn made(dice: &mut Dice) -> String {
    let count = 1 + dice.below(9);
    let at_a_time = 1 + dice.below(6);
    let mut text = format!(
        "let many = utf8.encode(join([\"0123456789abcdef\" for i in range(20)], \"\"))\n\
         action main() {{\n  let items = [{{a: [i], b: [], c: [[i]]}} for i in range({count})]\n  \
         let sum = 0\n  for k in range({}) {{ set sum += k }}\n  \
         one i r=items[i] b=slice(many, i, 200) each i in range({count}) parallel {at_a_time} as gave\n",
        dice.below(50)
    );
    for _ in 0..dice.below(4) {
        text.push_str(match dice.below(5) {
            0 => "  for g in gave { set sum += len(g.xs) }\n",
            1 => "  set gave[0].own.a += [1]\n",
            2 => "  set items[0].a += [1]\n",
            3 => "  say f\"{sum}\"\n",
            _ => "  for g in gave { set gave[0].xs += g.xs }\n",
        });
    }
    text.push_str("  return {gave: gave, items: items, sum: sum}\n}\n");
    text.push_str(
        "action inner(k: int) {\n  say f\"inner {k}\"\n  return k + 1\n}\n\
         action one(n: int, r: record, b: bytes) {\n  let sum = 0\n  let xs = []\n  let t = \"\"\n  \
         let own = r\n  let parts = []\n",
    );
    for at in 0..1 + dice.below(7) as usize {
        step(dice, &mut text, at);
    }
    text.push_str("  return {xs: xs, t: t, own: own, parts: parts}\n}\n");
    text
}

/// The same result, the same calls and the same units, whatever order the uses go on in; and
/// the limit is reached by the one where it is reached by the other.
#[test]
fn a_run_counts_the_same_with_its_uses_apart() {
    let mut dice = Dice(0x5eed_1234_abcd_0001);
    let (mut with_uses, mut past) = (0, 0);
    for round in 0..150 {
        let source = made(&mut dice);
        let most = 1 + dice.below(5) as u32;
        let ample = (Some(1_000_000), Some(1_000));
        let turns = in_turns(&source, ample);
        let (beside, handed) = apart(&source, ample, most, &mut dice);
        assert_eq!(turns, beside, "round {round}\n{source}");
        assert!(turns.how.starts_with("done "), "{}\n{source}", turns.how);
        with_uses += usize::from(handed > 1);
        // With as much as it takes, it takes no less; and with less, it is past the limit.
        let exact = (Some(turns.units), Some(turns.calls));
        let (same, _) = apart(&source, exact, most, &mut dice);
        assert_eq!(
            turns, same,
            "round {round}, with no more than it takes\n{source}"
        );
        let short = match dice.below(2) {
            0 if turns.calls > 0 => (Some(turns.units), Some(dice.below(turns.calls))),
            _ => (Some(dice.below(turns.units)), Some(turns.calls)),
        };
        // A place gives at least one of each.
        if short.0 == Some(0) || short.1 == Some(0) {
            continue;
        }
        let (turns, (beside, _)) = (
            in_turns(&source, short),
            apart(&source, short, most, &mut dice),
        );
        for came in [&turns, &beside] {
            assert!(
                came.how.starts_with("failed limit: "),
                "{}\n{source}",
                came.how
            );
            // What the steps did, and beside it a tenth for the deferred ones.
            assert!(came.spent.0 <= short.0.unwrap(), "{came:?}\n{source}");
            assert!(came.spent.1 <= short.1.unwrap(), "{came:?}\n{source}");
            let calls = short.1.unwrap();
            assert!(
                came.calls <= calls + calls.div_ceil(10),
                "{came:?}\n{source}"
            );
        }
        past += 1;
    }
    assert!(with_uses > 100 && past > 80, "{with_uses} {past}");
}

/// The run with each use in a thread of its own. `say` may take a while. `words` are those of
/// the run and of each of its uses, which end all of them as soon as a use says "ends".
fn in_threads(source: &'static str, limits: Limits, words: &'static [AtomicBool]) -> Came {
    let loaded_here = loaded(source, limits);
    let (mut desk, zone) = (Desk::default(), Ahead(0));
    let mut run = loaded_here.start("main", Record::default()).expect("main");
    run.apart_within_limits(8);
    if let Some(word) = words.first() {
        run.stop_at(word);
    }
    let mut of_uses = words.iter().skip(1);
    let (says, hears) = mpsc::channel::<Heard>();
    let mut open = 0;
    let mut needs = run.go(None, &mut desk, &zone);
    loop {
        needs = match needs {
            Needs::Use { id, of, .. } => {
                let (says, word) = (says.clone(), of_uses.next());
                std::thread::spawn(move || {
                    let how = does(source, limits, of, word, words, &says);
                    says.send(Heard::Ended(id, how)).expect("the run listens");
                });
                open += 1;
                run.go(None, &mut desk, &zone)
            }
            Needs::Call { id, args, .. } => {
                let gave = desk.does(&args);
                run.go(Some((id, Reply::Gave(gave))), &mut desk, &zone)
            }
            Needs::Answers => match hears.recv_timeout(Duration::from_secs(60)) {
                Ok(Heard::Said(line)) => {
                    desk.0.borrow_mut().push(line);
                    Needs::Answers
                }
                Ok(Heard::Ended(id, how)) => {
                    open -= 1;
                    let reply = match how {
                        How::Gave(gave) => Reply::Gave(gave.into_value()),
                        How::Failed(failure) => Reply::Failed(failure.into_failure()),
                        How::Stopped => Reply::Stopped,
                        How::Ended => Reply::Ended,
                    };
                    run.go(Some((id, reply)), &mut desk, &zone)
                }
                Err(_) => panic!("the uses wait for one another"),
            },
            ended => {
                assert_eq!(open, 0, "the run ended with uses open");
                while let Ok(Heard::Said(line)) = hears.try_recv() {
                    desk.0.borrow_mut().push(line);
                }
                return came(&ended, &desk, &run);
            }
        };
    }
}

enum Heard {
    Said(String),
    Ended(u32, How),
}

enum How {
    Gave(Sent),
    Failed(SentFailure),
    Stopped,
    Ended,
}

fn does(
    source: &str,
    limits: Limits,
    of: UseApart,
    word: Option<&'static AtomicBool>,
    words: &[AtomicBool],
    says: &mpsc::Sender<Heard>,
) -> How {
    let loaded = loaded(source, limits);
    let (mut desk, zone) = (Desk::default(), Ahead(0));
    let mut run = loaded.start_apart(of).expect("the action of the use");
    if let Some(word) = word {
        run.stop_at(word);
    }
    let mut needs = run.go(None, &mut desk, &zone);
    loop {
        needs = match needs {
            Needs::Call { id, args, .. } => {
                let gave = desk.does(&args);
                for line in desk.0.take() {
                    if line == "\"ends\"" {
                        for word in words {
                            word.store(true, Ordering::Relaxed);
                        }
                    }
                    says.send(Heard::Said(line)).expect("the run listens");
                }
                run.go(Some((id, Reply::Gave(gave))), &mut desk, &zone)
            }
            Needs::Done(_) if run.has_stopped() => return How::Stopped,
            Needs::Done(value) => return How::Gave(Sent::of(&value)),
            Needs::Failed(failure) => return How::Failed(SentFailure::of(&failure)),
            Needs::Stopped => return How::Ended,
            other => panic!("a use that is apart came to {other:?}"),
        };
    }
}

const SUMS: &str = r#"
action main() {
  one n each n in [20000, 1, 30000, 500, 40000, 7] parallel 4 as sums
  return sums
}
action one(n: int) {
  let sum = 0
  for k in range(n) { set sum += k }
  say f"{n}"
  return sum
}
"#;

#[test]
fn threads_have_together_what_the_place_gives_the_run() {
    let ample = (Some(10_000_000), Some(100));
    let turns = in_turns(SUMS, ample);
    assert_eq!(turns.calls, 6);
    assert_eq!(in_threads(SUMS, ample, &[]), turns);
    // With no more than it takes: one that finds nothing waits for what the others give back.
    let exact = (Some(turns.units), Some(6));
    for _ in 0..8 {
        assert_eq!(in_threads(SUMS, exact, &[]), turns);
    }
    // One less of either, and the run is past the limit that the place sets.
    let short = in_threads(SUMS, (Some(turns.units - 1), Some(6)), &[]);
    let most = turns.units - 1;
    assert_eq!(
        short.how,
        format!("failed limit: the work passed the limit of {most} units none")
    );
    assert_eq!(short.spent.0, most);
    let short = in_threads(SUMS, (Some(turns.units), Some(5)), &[]);
    assert_eq!(
        short.how,
        "failed limit: the run passed the limit of 5 calls none"
    );
    assert_eq!((short.calls, short.spent.1), (5, 5));
}

/// A place may limit one of the two alone.
#[test]
fn what_has_no_limit_is_counted_all_the_same() {
    let whole = in_turns(SUMS, (Some(10_000_000), Some(100)));
    for limits in [(None, Some(6)), (Some(whole.units), None)] {
        assert_eq!(in_turns(SUMS, limits), whole);
        assert_eq!(in_threads(SUMS, limits, &[]), whole);
    }
}

/// The deferred steps of the run and of all its uses have one tenth, once the run has reached
/// a limit.
#[test]
fn the_deferred_steps_of_all_have_one_tenth() {
    let source = r#"
action main() {
  defer { say "main" }
  one n each n in range(8) parallel 8
}
action one(n: int) {
  defer { say f"bye {n}" }
  defer { say f"and {n}" }
  let sum = 0
  while sum >= 0 { set sum += 1 }
}
"#;
    // Each use passes the units. Then there are two calls for the seventeen deferred steps.
    let came = in_threads(source, (Some(300_000), Some(20)), &[]);
    assert!(came.how.starts_with("failed limit: "), "{}", came.how);
    assert_eq!((came.calls, came.said.len()), (2, 2), "{came:?}");
    assert_eq!(came.spent, (300_000, 0));
}

/// A use is in the middle of its deferred steps when another one reaches the limit: it goes on
/// with the tenth, as it would in turns.
#[test]
fn deferred_steps_go_on_where_another_use_reaches_the_limit() {
    for (step, limits) in [
        ("", (Some(100_000), Some(1000))),
        ("look \"x\"", (Some(10_000_000), Some(60))),
    ] {
        let source = format!(
            r#"
action main() {{
  one n each n in [1, 2] parallel 2
}}
action one(n: int) {{
  defer {{
    say f"a {{n}}"
    let long = [i for i in range(2000)]
    say f"b {{n}} {{len(long)}}"
  }}
  let sum = 0
  while n == 2 {{
    {step}
    set sum += 1
  }}
}}
"#
        );
        let loaded = loaded(&source, limits);
        let (mut desk, zone) = (Desk::default(), Ahead(0));
        let mut run = loaded.start("main", Record::default()).expect("main");
        run.apart_within_limits(8);
        let mut uses = Vec::new();
        while let Needs::Use { id, of, .. } = run.go(None, &mut desk, &zone) {
            uses.push((id, loaded.start_apart(of).expect("the action of the use")));
        }
        let [(first, one), (second, other)] = &mut uses[..] else {
            panic!("two uses");
        };
        let Needs::Call { id, args, .. } = one.go(None, &mut desk, &zone) else {
            panic!("the first use is at its deferred steps");
        };
        desk.does(&args);
        let to_the_end = |run: &mut Run, mut desk: Desk, mut needs: Needs| loop {
            needs = match needs {
                Needs::Call { id, args, .. } => {
                    let gave = desk.does(&args);
                    run.go(Some((id, Reply::Gave(gave))), &mut desk, &zone)
                }
                ended => return ended,
            };
        };
        let needs = other.go(None, &mut desk, &zone);
        let Needs::Failed(failure) = to_the_end(other, desk.clone(), needs) else {
            panic!("the second use reaches the limit");
        };
        let needs = one.go(Some((id, Reply::Gave(Value::None))), &mut desk, &zone);
        let over = to_the_end(one, desk.clone(), needs);
        assert!(matches!(over, Needs::Done(_)), "{over:?}");
        let said = desk.0.borrow().clone();
        let said: Vec<&str> = (said.iter().map(String::as_str))
            .filter(|line| *line != "\"x\"")
            .collect();
        assert_eq!(said, ["\"a 1\"", "\"a 2\"", "\"b 2 2000\"", "\"b 1 2000\""]);
        let needs = run.go(Some((*first, Reply::Gave(Value::None))), &mut desk, &zone);
        assert!(matches!(needs, Needs::Answers), "{needs:?}");
        let needs = run.go(Some((*second, Reply::Failed(failure))), &mut desk, &zone);
        let Needs::Failed(failure) = needs else {
            panic!("the run has reached the limit: {needs:?}");
        };
        assert_eq!(failure.code.as_str(), "limit");
    }
}

/// Where one use has reached a limit, the others are over with the run, and each of them says
/// that limit: one that computes says the calls where these were spent, and one that makes a
/// call the units.
#[test]
fn every_use_says_the_limit_that_the_run_reached() {
    let source = r#"
action main() {
  one n each n in [1, 2] parallel 2
}
action one(n: int) {
  say "here"
  let sum = 0
  if n == 1 {
    while true { look "x" }
  } else {
    while true { set sum += 1 }
  }
}
"#;
    for (limits, first, says) in [
        (
            (Some(100_000_000), Some(8)),
            0,
            "the run passed the limit of 8 calls",
        ),
        (
            (Some(100_000), Some(1_000_000)),
            1,
            "the work passed the limit of 100000 units",
        ),
    ] {
        let loaded = loaded(source, limits);
        let (mut desk, zone) = (Desk::default(), Ahead(0));
        let mut run = loaded.start("main", Record::default()).expect("main");
        run.apart_within_limits(8);
        let mut uses = Vec::new();
        while let Needs::Use { of, .. } = run.go(None, &mut desk, &zone) {
            let mut one = loaded.start_apart(of).expect("the action of the use");
            let Needs::Call { id, .. } = one.go(None, &mut desk, &zone) else {
                panic!("the use says that it is here");
            };
            uses.push((id, one));
        }
        assert_eq!(uses.len(), 2);
        uses.rotate_left(first);
        for (id, one) in &mut uses {
            let needs = one.go(Some((*id, Reply::Gave(Value::None))), &mut desk, &zone);
            let Needs::Failed(failure) = needs else {
                panic!("the use is over: {needs:?}");
            };
            assert_eq!(&*failure.message, says);
        }
    }
}

/// Where one use reads the fact `turn`, another one goes on to its end.
struct Beside(Desk, Option<(u32, Run)>);

impl Facts for Beside {
    fn fact(&mut self, _: &str, _: &[Value]) -> Fallible<Value> {
        let (id, mut other) = self.1.take().expect("the other use");
        let reply = Some((id, Reply::Gave(Value::None)));
        let needs = other.go(reply, &mut self.0, &Ahead(0));
        assert!(matches!(needs, Needs::Failed(_)), "{needs:?}");
        Ok(Value::Int(1))
    }

    fn act(&mut self, act: &Act<'_>) -> Option<Fallible<Value>> {
        self.0.act(act)
    }
}

/// A use that has units in hand makes no call once another one has spent the calls, also where
/// a `defer` of its own is over: only what is put off has the tenth.
#[test]
fn a_use_makes_no_call_once_the_calls_are_spent() {
    for before in ["", "put_off"] {
        let source = format!(
            r#"
action main() {{
  one n each n in [1, 2] parallel 2
}}
action one(n: int) {{
  say "here"
  if n == 2 {{
    while true {{ look "x" }}
  }}
  {before}
  let x = turn
  say "never"
}}
action put_off() {{
  defer {{ look "over" }}
}}
"#
        );
        let loaded = loaded(&source, (Some(1_000_000), Some(100)));
        let (mut desk, zone) = (Desk::default(), Ahead(0));
        let mut run = loaded.start("main", Record::default()).expect("main");
        run.apart_within_limits(8);
        let mut uses = Vec::new();
        while let Needs::Use { of, .. } = run.go(None, &mut desk, &zone) {
            let mut one = loaded.start_apart(of).expect("the action of the use");
            let Needs::Call { id, .. } = one.go(None, &mut desk, &zone) else {
                panic!("the use says that it is here");
            };
            uses.push((id, one));
        }
        let other = uses.pop();
        let (id, mut one) = uses.pop().expect("two uses");
        let reply = Some((id, Reply::Gave(Value::None)));
        let needs = one.go(reply, &mut Beside(desk, other), &zone);
        let Needs::Failed(failure) = needs else {
            panic!("there is no call left: {needs:?}");
        };
        assert_eq!(&*failure.message, "the run passed the limit of 100 calls");
    }
}

/// A desk whose `look` sets the word of the host.
struct Ends(Desk, &'static AtomicBool);

impl Facts for Ends {
    fn fact(&mut self, name: &str, args: &[Value]) -> Fallible<Value> {
        self.0.fact(name, args)
    }

    fn act(&mut self, act: &Act<'_>) -> Option<Fallible<Value>> {
        self.1.store(true, Ordering::Relaxed);
        self.0.act(act)
    }
}

/// A use that the word of its host ends does its deferred steps with what the steps of all
/// have: nobody has reached a limit by that.
#[test]
fn a_use_that_its_host_ends_has_more_than_the_tenth() {
    static WORD: AtomicBool = AtomicBool::new(false);
    let source = r#"
action main() {
  one n each n in range(1) parallel 2
}
action one(n: int) {
  let i = 0
  defer {
    let j = 0
    while j < 1000 { set j += 1 }
    say f"{j} put off"
  }
  look "ends"
  while true { set i += 1 }
}
"#;
    let loaded = loaded(source, (Some(20_000), None));
    let (desk, zone) = (Desk::default(), Ahead(0));
    let mut desk = Ends(desk, &WORD);
    let mut run = loaded.start("main", Record::default()).expect("main");
    run.apart_within_limits(8);
    let Needs::Use { of, .. } = run.go(None, &mut desk, &zone) else {
        panic!("the run hands out its use");
    };
    let mut one = loaded.start_apart(of).expect("the action of the use");
    one.stop_at(&WORD);
    let needs = one.go(None, &mut desk, &zone);
    let Needs::Call { id, args, .. } = needs else {
        panic!("the deferred steps are not done: {needs:?}");
    };
    desk.0.does(&args);
    let needs = one.go(Some((id, Reply::Gave(Value::None))), &mut desk, &zone);
    let Needs::Failed(failure) = needs else {
        panic!("the host ended it: {needs:?}");
    };
    assert_eq!(&*failure.message, "the host ended the run");
    assert_eq!(*desk.0.0.borrow(), ["\"ends\"", "\"1000 put off\""]);
    assert!(one.spent().units < 20_000, "{}", one.spent().units);
}

/// The run itself looks at the word of its host after uses of its own were in other threads.
#[test]
fn the_word_ends_a_run_that_had_uses() {
    static WORD: AtomicBool = AtomicBool::new(false);
    let source = r#"
action main() {
  one n each n in range(2) parallel 2
  look "ends"
  let i = 0
  while i < 2000000 { set i += 1 }
}
action one(n: int) {
  return n
}
"#;
    let loaded = loaded(source, (Some(u64::MAX / 2), None));
    let (desk, zone) = (Desk::default(), Ahead(0));
    let mut desk = Ends(desk, &WORD);
    let mut run = loaded.start("main", Record::default()).expect("main");
    run.apart_within_limits(8);
    run.stop_at(&WORD);
    let mut uses = Vec::new();
    while let Needs::Use { id, of, .. } = run.go(None, &mut desk, &zone) {
        uses.push((id, loaded.start_apart(of).expect("the action of the use")));
    }
    assert_eq!(uses.len(), 2);
    let mut ended = None;
    for (id, mut one) in uses {
        let needs = one.go(None, &mut desk, &zone);
        let gave = reply_of(&one, needs);
        ended = Some(run.go(Some((id, gave)), &mut desk, &zone));
    }
    let Some(Needs::Failed(failure)) = ended else {
        panic!("the host ended it: {ended:?}");
    };
    assert_eq!(&*failure.message, "the host ended the run");
}

/// The word of the host ends a use that computes, and one that waits for units.
#[test]
fn the_word_of_the_host_ends_the_uses() {
    static WORDS: [AtomicBool; 4] = [const { AtomicBool::new(false) }; 4];
    let source = r#"
action main() {
  one n each n in range(3) parallel 3
}
action one(n: int) {
  if n == 1 { say "ends" }
  let sum = 0
  while true { set sum += 1 }
}
"#;
    let came = in_threads(source, (Some(u64::MAX / 2), Some(20)), &WORDS);
    assert!(
        came.how.starts_with("failed limit: ") || came.how == "stopped",
        "{}",
        came.how
    );
    assert_eq!(came.said, ["\"ends\""]);
}

/// How many uses the host is handed, where what the run comes to is what it comes to in turns.
/// At a place without limits each use has its own count.
fn handed(source: &str, limits: Limits) -> usize {
    let mut turns = in_turns(source, limits);
    let (beside, handed) = apart(source, limits, 8, &mut Dice(7));
    if limits == (None, None) {
        turns.units = beside.units;
        turns.calls = beside.calls;
        turns.spent = beside.spent;
    }
    assert_eq!(turns, beside, "{source}");
    handed
}

#[test]
fn what_may_wait_takes_turns_at_a_place_with_limits() {
    let limits = (Some(1_000_000), Some(100));
    let free = (None, None);
    let of = |body: &str, call: &str| {
        format!(
            "action main() {{\n  {call}\n}}\naction one(n: int) {{\n  {body}\n}}\naction rests() {{\n  wait 1s\n}}\n"
        )
    };
    let call = "one n each n in range(3) parallel 2 as all\n  return all";
    for (body, call, at_limits, at_none) in [
        ("return n", call, 3, 3),
        ("say f\"{n}\"", call, 3, 3),
        ("wait 1s\n  return n", call, 0, 3),
        ("rests\n  return n", call, 0, 3),
        (
            "return n",
            "one n retry 2 wait 1s each n in range(3) parallel 2",
            0,
            3,
        ),
        (
            "return n",
            "one n retry 2 each n in range(3) parallel 2",
            3,
            3,
        ),
        ("return n", "one n each n in range(3) concurrent 2", 0, 0),
        (
            "return n",
            "defer { one n each n in range(3) parallel 2 }",
            0,
            0,
        ),
    ] {
        let source = of(body, call);
        assert_eq!(handed(&source, limits), at_limits, "{source}");
        if at_none == 3 && body.contains("wait") || body.contains("rests") {
            continue;
        }
        assert_eq!(handed(&source, free), at_none, "{source}");
    }
}

/// A call inside a use of another call takes turns: at the one, other uses of the run go on.
#[test]
fn only_the_steps_of_the_run_itself_hand_out_uses() {
    let source = r#"
action main() {
  outer n each n in range(2) concurrent 2 as all
  outer 7 as more
  return [all, more]
}
action outer(n: int) {
  one n + k each k in range(3) parallel 3 as got
  return got
}
action one(n: int) {
  return n * 2
}
"#;
    assert_eq!(handed(source, (Some(1_000_000), Some(100))), 3);
    assert_eq!(handed(source, (None, None)), 9);
}

/// What the host asks the source of its events for, it asks over the one pipe that it has.
#[test]
fn an_action_of_a_source_is_done_by_the_run() {
    let source = r#"
action main() {
  one n each n in range(3) parallel 2 as all
  return all
}
action one(n: int) {
  return asks(f"{n}")
}
action asks(text: text) {
  outside.ask text as gave
  return gave
}
"#
    .replace(
        "return asks(f\"{n}\")",
        "asks f\"{n}\" as gave\n  return gave",
    );
    for limits in [(Some(1_000_000), Some(100)), (None, None)] {
        assert_eq!(handed(&source, limits), 0);
    }
}

/// What is handed to a use in another thread is copied, and the run does not count that. So
/// it hands out no more once it has copied as much as it may count.
#[test]
fn a_run_copies_no_more_than_it_may_count() {
    let source = r#"
action main() {
  let long = join(["0123456789abcdef" for i in range(40000)], "")
  one long n each n in range(200) parallel 2 as all
  return sum(all)
}
action one(t: text, n: int) {
  return n
}
"#
    .replace("one long n each", "one long n=n each");
    // 640,000 bytes are 10,000 units, and a run that may count 1,000,000 copies some hundred.
    let handed_out = handed(&source, (Some(1_000_000), None));
    assert!((95..=105).contains(&handed_out), "{handed_out}");
}

/// Once a run has copied that much, its uses take turns in it, and none of these begins while
/// another thread has a part of what the run may count: the run would wait for it, and with it
/// every other run of its host.
#[test]
fn the_run_does_no_use_itself_while_others_are_out() {
    let source = r#"
action main() {
  let long = join(["0123456789abcdef" for i in range(40000)], "")
  for round in range(6) {
    one long n=n each n in range(3) parallel 3
    wait 1s
  }
}
action one(t: text, n: int) {
  say text(n)
}
"#;
    let loaded = loaded(source, (Some(135_000), None));
    let (mut desk, zone) = (Desk::default(), Ahead(0));
    let mut run = loaded.start("main", Record::default()).expect("main");
    run.apart_within_limits(3);
    let (mut out, mut handed, mut in_turns) = (Vec::new(), 0, 0);
    let mut needs = run.go(None, &mut desk, &zone);
    loop {
        let answer = match needs {
            Needs::Use { id, .. } => {
                handed += 1;
                out.push(id);
                None
            }
            Needs::Answers => Some((out.remove(0), Reply::Gave(Value::None))),
            Needs::Call { id, .. } => {
                in_turns += 1;
                assert_eq!(out, [0; 0], "{handed} were handed out");
                Some((id, Reply::Gave(Value::None)))
            }
            Needs::Wait { id, .. } => Some((id, Reply::Go)),
            Needs::Done(_) => break,
            other => panic!("{other:?}"),
        };
        needs = run.go(answer, &mut desk, &zone);
    }
    assert_eq!(handed + in_turns, 18);
    // The last ones were handed out in the middle of a round.
    assert!(handed > 3 && handed % 3 != 0, "{handed}");
}

/// A use whose `defer` is over does steps as before, and has no tenth until the limit is
/// reached.
#[test]
fn a_use_has_no_tenth_behind_its_deferred_steps() {
    let source = r#"
action main() {
  one n each n in range(1) parallel 2
}
action one(n: int) {
  put_off
  let i = 0
  while i < 1000 {
    look text(i)
    set i += 1
  }
}
action put_off() {
  defer { look "over" }
  look "begun"
}
"#;
    for units in [300, 500, 1_000] {
        let turns = in_turns(source, (Some(units), None));
        let (beside, handed) = apart(source, (Some(units), None), 8, &mut Dice(7));
        assert_eq!(handed, 1);
        assert_eq!((turns.how, turns.said), (beside.how, beside.said));
    }
}

/// A use that fails, and one that ends the run, are what they are in turns.
#[test]
fn a_failure_and_a_stop_are_those_of_the_use() {
    let limits = (Some(1_000_000), Some(100));
    let of = |body: &str| {
        format!(
            "action main() {{\n  one n each n in range(1) parallel 2 as all else {{ return [failed.code, failed.message, failed.result] }}\n  return all\n}}\naction one(n: int) {{\n  let xs = [n, [n]]\n  {body}\n}}\n"
        )
    };
    for body in [
        "fail {code: \"busy\", message: \"later\", result: {xs: xs}}",
        "stop",
        "return 1 / n",
        "return xs[9]",
    ] {
        assert_eq!(handed(&of(body), limits), 1, "{body}");
    }
}

/// It counts with the run that asked for it, which another process cannot.
#[test]
fn a_use_with_limits_is_not_written_for_another_process() {
    let loaded = loaded(SUMS, (Some(10_000_000), None));
    let mut desk = Desk::default();
    let mut run = loaded.start("main", Record::default()).expect("main");
    run.apart_within_limits(2);
    let Needs::Use { of, .. } = run.go(None, &mut desk, &Ahead(0)) else {
        panic!("no use is handed out");
    };
    let mut bytes = Vec::new();
    of.write(&mut bytes);
    assert_eq!(UseApart::read(&mut &*bytes), None);
}

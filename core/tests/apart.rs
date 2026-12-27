//! The uses of a call with `parallel`: what a file may write there, and how a run
//! hands them to a host that does them apart from it.

use std::cell::RefCell;
use std::rc::Rc;

use cotl_core::{
    Ahead, Facts, Failure, FailureCode, Fallible, Files, Host, Level, Loaded, Needs, Pack, Place,
    Record, Reply, Sent, SentFailure, UseApart, UseError, Used, Value, load,
};

/// A pack of a host that holds something for each run: its input, and what it has on.
const PACK: &str = r#"{
  "pack": "desk",
  "facts": [
    {"name": "folder", "type": {"type": "string"}},
    {"name": "input", "type": {"type": "string"}, "of_run": true},
    {"name": "typed", "stream": true, "of_run": true}
  ],
  "actions": [
    {"name": "say", "main": "text",
     "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}},
    {"name": "boom", "main": "code",
     "params": {"type": "object", "properties": {"code": {"type": "string"}}, "required": ["code"]}},
    {"name": "flaky", "main": "key",
     "params": {"type": "object", "properties": {"key": {"type": "string"}}, "required": ["key"]}},
    {"name": "switch", "main": "name", "of_run": true,
     "params": {"type": "object", "properties": {"name": {"type": "string"}}, "required": ["name"]}}
  ]
}"#;

const LIB: &str = r#"
let typed_all = input
fn first_typed() = split(typed_all, " ")[0]
action plain(k: int) {
  return k + 100
}
action asks() {
  return first_typed()
}
action spread(k: int) {
  say "x" each j in range(2) concurrent 2
  return k
}
"#;

struct Folder;

impl Files for Folder {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        match path {
            "lib.cotl" => Ok(Used {
                name: path.to_owned(),
                text: LIB.to_owned(),
            }),
            _ => Err(format!("no file `{path}`").into()),
        }
    }
}

fn place(limits: &str) -> Host {
    let place = format!(
        "{{\"place\": \"run\", \"level\": 3, \"packs\": [\"desk\"], \"parallel\": 64{limits}}}"
    );
    let packs = vec![Pack::from_json(PACK).expect("the pack")];
    Host::new(Place::from_json(&place).expect("the place"), packs).expect("the host")
}

fn loaded_at(source: &str, limits: &str) -> Loaded {
    load("main.cotl", source, &place(limits), &mut Folder)
        .unwrap_or_else(|findings| panic!("{source}\n{findings:#?}"))
}

/// The errors of a file that is not loaded, each as its line, its code, its message
/// and its fix.
fn refused(source: &str) -> Vec<String> {
    let Err(findings) = load("main.cotl", source, &place(""), &mut Folder) else {
        return Vec::new();
    };
    let errors = findings.iter().filter(|found| found.level == Level::Error);
    errors
        .map(|found| {
            format!(
                "{}:{} {} {} [{}]",
                found.start.line,
                found.start.column,
                found.code.as_str(),
                found.message,
                found.fix.as_deref().unwrap_or("-")
            )
        })
        .collect()
}

/// What the runs said, in the order in which they said it, and how often each key
/// of `flaky` was used. The runs of one test share it, as the runs of one host share
/// its output.
#[derive(Clone, Default)]
struct Desk {
    said: Rc<RefCell<Vec<String>>>,
    tried: Rc<RefCell<Vec<String>>>,
}

impl Facts for Desk {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        match name {
            "folder" => Ok(Value::text("/src")),
            "input" => Ok(Value::text("typed words")),
            _ => Err(Failure::new(
                FailureCode::NotThere,
                format!("no fact `{name}`"),
            )),
        }
    }
}

impl Desk {
    fn does(&mut self, action: &str, args: &Record) -> Reply {
        let text = |name: &str| match args.get_str(name) {
            Some(Value::Text(text)) => text.as_str().to_owned(),
            _ => String::new(),
        };
        match action {
            "say" => {
                self.said.borrow_mut().push(text("text"));
                Reply::Gave(Value::None)
            }
            "boom" => Reply::Failed(Failure::new(FailureCode::named(&text("code")), "boom")),
            // Fails the first time that it is used with a key, and then gives the key.
            "flaky" => {
                let key = text("key");
                let before = self.tried.borrow().contains(&key);
                self.tried.borrow_mut().push(key.clone());
                if before {
                    Reply::Gave(Value::text(key))
                } else {
                    Reply::Failed(Failure::new(FailureCode::named("busy"), "busy"))
                }
            }
            other => Reply::Failed(Failure::new(
                FailureCode::NotThere,
                format!("no action `{other}`"),
            )),
        }
    }
}

/// How a run ended, in a line.
fn how(ended: &Needs) -> String {
    match ended {
        Needs::Done(value) => {
            let mut written = String::new();
            cotl_core::tools::ops::write(value, &mut written);
            format!("done {written}")
        }
        Needs::Failed(failure) => format!("failed {}: {}", failure.code.as_str(), failure.message),
        Needs::Stopped => "stopped".to_owned(),
        other => panic!("the run has not ended: {other:?}"),
    }
}

/// Does a use to its end where the files were loaded once more, and gives the answer
/// to it. What goes over is written out, as it is between two threads.
fn does_apart(loaded: &Loaded, desk: &mut Desk, of: UseApart) -> Reply {
    let mut run = loaded.start_apart(of).expect("the action of the use");
    let zone = Ahead(0);
    let mut needs = run.go(None, desk, &zone);
    loop {
        needs = match needs {
            Needs::Call {
                id, action, args, ..
            } => {
                let reply = desk.does(&action, &args);
                run.go(Some((id, reply)), desk, &zone)
            }
            Needs::Wait { id, .. } => run.go(Some((id, Reply::Go)), desk, &zone),
            Needs::Done(_) if run.has_stopped() => return Reply::Stopped,
            Needs::Done(value) => return Reply::Gave(Sent::of(&value).into_value()),
            Needs::Failed(failure) => {
                return Reply::Failed(SentFailure::of(&failure).into_failure());
            }
            other => panic!("a use that is apart came to {other:?}"),
        };
    }
}

/// What came of a run whose host does uses apart.
struct Ran {
    how: String,
    said: Vec<String>,
    /// How many uses the host was handed, and the most that were open at a time.
    handed: usize,
    most_open: usize,
}

/// Runs an action with a host that does at most so many uses apart at a time. The
/// uses that are open are done one at a time, the one that was asked last first where
/// `latest` says so, and the first otherwise.
fn ran_at(source: &str, limits: &str, most: u32, latest: bool) -> Ran {
    let loaded = loaded_at(source, limits);
    // The files once more, as another thread has them.
    let elsewhere = loaded_at(source, limits);
    let mut desk = Desk::default();
    let zone = Ahead(0);
    let mut run = loaded.start("main", Record::default()).expect("main");
    run.apart(most);
    let mut open: Vec<(u32, UseApart)> = Vec::new();
    let (mut handed, mut most_open) = (0, 0);
    let mut needs = run.go(None, &mut desk, &zone);
    loop {
        needs = match needs {
            Needs::Call {
                id, action, args, ..
            } => {
                let reply = desk.does(&action, &args);
                run.go(Some((id, reply)), &mut desk, &zone)
            }
            Needs::Wait { id, .. } => run.go(Some((id, Reply::Go)), &mut desk, &zone),
            Needs::Use { id, of, .. } => {
                handed += 1;
                open.push((id, of));
                most_open = most_open.max(open.len());
                run.go(None, &mut desk, &zone)
            }
            Needs::Answers => {
                assert!(!open.is_empty(), "the run waits, and nothing is open");
                let (id, of) = if latest {
                    open.pop().expect("a use")
                } else {
                    open.remove(0)
                };
                let reply = does_apart(&elsewhere, &mut desk, of);
                run.go(Some((id, reply)), &mut desk, &zone)
            }
            ended => {
                assert!(open.is_empty(), "the run ended with uses open");
                return Ran {
                    how: how(&ended),
                    said: desk.said.take(),
                    handed,
                    most_open,
                };
            }
        };
    }
}

fn ran(source: &str, most: u32, latest: bool) -> Ran {
    ran_at(source, "", most, latest)
}

const DOUBLES: &str = r#"
action main() {
  double k each k in range(5) parallel 3 as doubled
  return doubled
}
action double(k: int) {
  return k * 2
}
"#;

#[test]
fn the_uses_of_a_call_with_parallel_are_handed_to_a_host_that_does_them() {
    for latest in [false, true] {
        let ran = ran(DOUBLES, 8, latest);
        assert_eq!(ran.how, "done [0, 2, 4, 6, 8]");
        // Five uses, and never more than the call says at a time.
        assert_eq!((ran.handed, ran.most_open), (5, 3));
    }
}

#[test]
fn no_more_uses_are_handed_over_than_the_host_does_at_a_time() {
    let ran = ran(DOUBLES, 2, true);
    assert_eq!(ran.how, "done [0, 2, 4, 6, 8]");
    assert_eq!((ran.handed, ran.most_open), (5, 2));
}

#[test]
fn a_host_that_does_no_use_apart_is_handed_none() {
    // The uses take turns in the run, and give the same.
    let ran = ran(DOUBLES, 0, false);
    assert_eq!(ran.how, "done [0, 2, 4, 6, 8]");
    assert_eq!(ran.handed, 0);
}

#[test]
fn the_uses_of_a_call_with_concurrent_stay_in_the_run() {
    let source = DOUBLES.replace("parallel 3", "concurrent 3");
    let ran = ran(&source, 8, false);
    assert_eq!(ran.how, "done [0, 2, 4, 6, 8]");
    assert_eq!(ran.handed, 0);
}

#[test]
fn a_run_that_is_held_to_units_or_to_calls_hands_out_nothing() {
    for limits in [", \"units\": 100000", ", \"calls\": 100"] {
        let loaded = loaded_at(DOUBLES, limits);
        assert!(!loaded.may_hand_out());
        let ran = ran_at(DOUBLES, limits, 8, false);
        assert_eq!(ran.how, "done [0, 2, 4, 6, 8]");
        assert_eq!(ran.handed, 0);
    }
    assert!(loaded_at(DOUBLES, "").may_hand_out());
}

#[test]
fn an_action_of_the_pack_is_asked_as_ever() {
    let source = r#"
action main() {
  say f"{k}" each k in range(3) parallel 2
}
"#;
    let ran = ran(source, 8, false);
    assert_eq!(ran.how, "done none");
    assert_eq!(
        (ran.handed, ran.said),
        (0, vec!["0".to_owned(), "1".into(), "2".into()])
    );
}

#[test]
fn the_step_fails_with_the_failure_of_the_earliest_element() {
    let source = r#"
action main() {
  work k each k in range(5) parallel 5 as got else {
    return f"{failed.code}: {failed.message}"
  }
  return got
}
action work(k: int) {
  defer { say f"tidy {k}" }
  if k == 1 { boom "first" }
  if k == 3 { fail {code: "third", message: "of mine", result: [k, "three"]} }
  return k
}
"#;
    for latest in [false, true] {
        let ran = ran(source, 8, latest);
        assert_eq!(ran.how, "done \"first: boom\"", "latest: {latest}");
        // Every use that had begun was awaited, and did what it put off.
        assert_eq!(ran.said.len(), 5);
    }
}

#[test]
fn a_failure_comes_back_with_what_it_carries() {
    let source = r#"
action main() {
  work 3 each k in [1] parallel 1 else {
    return [failed.code, failed.message, failed.result, failed.final]
  }
}
action work(k: int) {
  fail {code: "third", message: "of mine", result: [k, {deep: ["three"]}], final: true}
}
"#;
    let ran = ran(source, 8, false);
    assert_eq!(
        ran.how,
        r#"done ["third", "of mine", [3, {deep: ["three"]}], true]"#
    );
}

#[test]
fn a_value_that_holds_a_list_twice_goes_over_as_what_it_holds() {
    // Sixty lists, each of the one before it twice: as a tree that is more elements
    // than a machine can hold, and as what the run holds it is sixty lists. It
    // goes to the use, comes back in what the use gives, and comes back in what a
    // failure carries, each in no time.
    let source = r#"
action main() {
  let x = "a"
  for i in range(60) { set x = [x, x] }
  more x each k in [1, 2] parallel 2 as got
  let seen = [len(got), len(got[0]), len(got[1][1][0].held)]
  fails x each k in [1] parallel 1 else {
    return seen + [failed.code, len(failed.result)]
  }
}
action more(v: list) {
  let y = {held: v}
  for i in range(60) { set y = {held: [y, y, v]} }
  return [v, [y, y]]
}
action fails(v: list) {
  fail {code: "mine", message: "no", result: [v, v, v]}
}
"#;
    for latest in [false, true] {
        let ran = ran(source, 8, latest);
        assert_eq!(ran.how, r#"done [2, 2, 3, "mine", 3]"#);
        assert_eq!(ran.handed, 3);
    }
}

#[test]
fn a_use_that_failed_is_tried_again_by_the_host() {
    let source = r#"
action main() {
  work f"key{k}" retry 1 each k in range(3) parallel 3 as got
  return got
}
action work(key) {
  flaky key as gave
  return gave
}
"#;
    let ran = ran(source, 8, false);
    assert_eq!(ran.how, r#"done ["key0", "key1", "key2"]"#);
    // Each use failed once, and was handed over once more.
    assert_eq!(ran.handed, 6);
}

#[test]
fn a_use_that_stops_ends_the_run_once_the_others_are_awaited() {
    let source = r#"
action main() {
  defer { say "tidy main" }
  work k each k in range(4) parallel 4
  say "never"
}
action work(k: int) {
  defer { say f"tidy {k}" }
  if k == 1 { stop }
  say f"did {k}"
}
"#;
    for latest in [false, true] {
        let ran = ran(source, 8, latest);
        assert_eq!(ran.how, "done none");
        assert_eq!(ran.handed, 4);
        assert_eq!(ran.said.last().map(String::as_str), Some("tidy main"));
        assert!(!ran.said.contains(&"never".to_owned()));
        assert!(!ran.said.contains(&"did 1".to_owned()));
        assert_eq!(
            ran.said
                .iter()
                .filter(|said| said.starts_with("did"))
                .count(),
            3
        );
    }
}

#[test]
fn an_action_of_a_used_file_is_handed_over() {
    let source = r#"
use "lib.cotl" as lib

action main() {
  lib.plain k each k in range(3) parallel 3 as got
  return got
}
"#;
    let ran = ran(source, 8, true);
    assert_eq!(ran.how, "done [100, 101, 102]");
    assert_eq!(ran.handed, 3);
}

#[test]
fn a_use_stands_as_deep_as_in_the_run_that_asked() {
    // Each use hands the next one over: the limit of the place is met all the same.
    let source = r#"
action main() {
  down 100 each one in [1] parallel 1 as got
  return got
}
action down(n: int) {
  if n == 0 { return 0 }
  down n - 1 each one in [1] parallel 1 as got
  return got[0] + 1
}
"#;
    let turns = ran(source, 0, false);
    let apart = ran(source, 8, false);
    assert_eq!(
        turns.how,
        "failed limit: actions of the file stand more than 64 deep inside one another"
    );
    assert_eq!(apart.how, turns.how);
    // A use that is done apart hands nothing over itself.
    assert_eq!(apart.handed, 1);
}

#[test]
fn a_host_that_ends_the_run_ends_the_uses_and_answers_for_each() {
    let source = r#"
action main() {
  defer { say "tidy main" }
  work k each k in range(4) parallel 2
  say "never"
}
action work(k: int) {
  return k
}
"#;
    let loaded = loaded_at(source, "");
    let mut desk = Desk::default();
    let zone = Ahead(0);
    let mut run = loaded.start("main", Record::default()).expect("main");
    run.apart(8);
    let mut open = Vec::new();
    let mut needs = run.go(None, &mut desk, &zone);
    while let Needs::Use { id, .. } = needs {
        open.push(id);
        needs = run.go(None, &mut desk, &zone);
    }
    assert!(matches!(needs, Needs::Answers), "{needs:?}");
    assert_eq!(open.len(), 2);
    // The host ends the run: the uses that it does are awaited, and nothing of the
    // action that waits for them is done before they are over.
    let waits = run.end(&mut desk, &zone);
    assert!(matches!(waits, Needs::Answers), "{waits:?}");
    assert!(desk.said.borrow().is_empty());
    let waits = run.go(Some((open[1], Reply::Ended)), &mut desk, &zone);
    assert!(matches!(waits, Needs::Answers), "{waits:?}");
    let mut needs = run.go(Some((open[0], Reply::Ended)), &mut desk, &zone);
    // No further use is handed over, and what the action put off is done.
    loop {
        needs = match needs {
            Needs::Call {
                id, action, args, ..
            } => {
                let reply = desk.does(&action, &args);
                run.go(Some((id, reply)), &mut desk, &zone)
            }
            ended => {
                assert_eq!(how(&ended), "stopped");
                break;
            }
        };
    }
    assert_eq!(*desk.said.borrow(), ["tidy main"]);
}

#[test]
fn a_deferred_step_that_failed_in_a_use_is_the_failure_of_the_run_that_was_ended() {
    let loaded = loaded_at(DOUBLES, "");
    let mut desk = Desk::default();
    let zone = Ahead(0);
    let mut run = loaded.start("main", Record::default()).expect("main");
    run.apart(1);
    let Needs::Use { id, .. } = run.go(None, &mut desk, &zone) else {
        panic!("a use")
    };
    let waits = run.end(&mut desk, &zone);
    assert!(matches!(waits, Needs::Answers), "{waits:?}");
    let failed = Reply::Failed(Failure::new(FailureCode::named("io"), "the disk is full"));
    let ended = run.go(Some((id, failed)), &mut desk, &zone);
    assert_eq!(how(&ended), "failed io: the disk is full");
}

#[test]
fn what_is_put_off_after_the_end_takes_turns_in_the_run() {
    let source = r#"
action main() {
  defer { work k each k in range(3) parallel 3 }
  work 9 each one in [1] parallel 1
}
action work(k: int) {
  say f"did {k}"
}
"#;
    let loaded = loaded_at(source, "");
    let mut desk = Desk::default();
    let zone = Ahead(0);
    let mut run = loaded.start("main", Record::default()).expect("main");
    run.apart(8);
    let Needs::Use { id, .. } = run.go(None, &mut desk, &zone) else {
        panic!("a use")
    };
    let waits = run.end(&mut desk, &zone);
    assert!(matches!(waits, Needs::Answers), "{waits:?}");
    let mut needs = run.go(Some((id, Reply::Ended)), &mut desk, &zone);
    loop {
        needs = match needs {
            Needs::Call {
                id, action, args, ..
            } => {
                let reply = desk.does(&action, &args);
                run.go(Some((id, reply)), &mut desk, &zone)
            }
            ended => {
                assert_eq!(how(&ended), "stopped");
                break;
            }
        };
    }
    assert_eq!(*desk.said.borrow(), ["did 0", "did 1", "did 2"]);
}

#[test]
fn a_use_is_done_in_another_thread() {
    let source = r#"
action main() {
  count n each n in [10, 200, 3000] parallel 3 as sums
  return sums
}
action count(n: int) {
  let sum = 0
  for k in range(n) { set sum += k }
  if n == 200 { fail {code: "odd", message: f"at {sum}", result: {sum: sum}} }
  return {n: n, sum: sum, parts: [f"{n}", [sum]]}
}
"#;
    let loaded = loaded_at(source, "");
    let mut desk = Desk::default();
    let zone = Ahead(0);
    let mut run = loaded.start("main", Record::default()).expect("main");
    run.apart(3);
    let mut open = Vec::new();
    let mut needs = run.go(None, &mut desk, &zone);
    while let Needs::Use { id, of, .. } = needs {
        // Each thread loads the files itself: nothing of a file that was loaded
        // goes from one thread to another.
        let thread = std::thread::spawn(move || {
            let loaded = loaded_at(source, "");
            let mut run = loaded.start_apart(of).expect("the action");
            match run.go(None, &mut Desk::default(), &Ahead(0)) {
                Needs::Done(value) => Ok(Sent::of(&value)),
                Needs::Failed(failure) => Err(SentFailure::of(&failure)),
                other => panic!("{other:?}"),
            }
        });
        open.push((id, thread));
        needs = run.go(None, &mut desk, &zone);
    }
    for (id, thread) in open.into_iter().rev() {
        assert!(matches!(needs, Needs::Answers), "{needs:?}");
        let reply = match thread.join().expect("the thread") {
            Ok(value) => Reply::Gave(value.into_value()),
            Err(failure) => Reply::Failed(failure.into_failure()),
        };
        needs = run.go(Some((id, reply)), &mut desk, &zone);
    }
    assert_eq!(how(&needs), "failed odd: at 19900");
    let Needs::Failed(failure) = needs else {
        unreachable!()
    };
    let mut written = String::new();
    cotl_core::tools::ops::write(&failure.result, &mut written);
    assert_eq!(written, "{sum: 19900}");
    assert_eq!(failure.at.as_ref().map(|at| at.line), Some(9));
}

#[test]
fn a_call_with_parallel_reaches_nothing_that_is_of_the_run() {
    let source = r#"
use "lib.cotl" as lib

let head = input

fn shout(text) = upper(head) + text

action direct(k) {
  switch k
}
action by_a_fact(k) {
  return input + k
}
action by_a_stream(k) {
  for line in typed { say line }
}
action by_a_chain(k) {
  middle k as got
  return got
}
action middle(k) {
  return shout(k)
}
action by_a_used_function(k) {
  return lib.first_typed() + k
}
action fine(k) {
  say f"{folder}/{k}"
}

action main() {
  direct k each k in ["a"] parallel 2
  by_a_fact k each k in ["a"] parallel 2
  by_a_stream k each k in ["a"] parallel 2
  by_a_chain k each k in ["a"] parallel 2
  by_a_used_function k each k in ["a"] parallel 2
  lib.asks each k in ["a"] parallel 2
  lib.plain 1 each k in ["a"] parallel 2
  fine k each k in ["a"] parallel 2
  direct k each k in ["a"] concurrent 2
  by_a_chain k each k in ["a"] concurrent 2
  lib.asks each k in ["a"] concurrent 2
  switch k each k in ["a"] parallel 2
}
"#;
    let tail = "of the run: the uses of a call with `parallel` are apart from the run [concurrent]";
    assert_eq!(
        refused(source),
        [
            format!("32:28 not_here the action `direct` uses the action `switch`, which is {tail}"),
            format!("33:31 not_here the action `by_a_fact` uses the fact `input`, which is {tail}"),
            format!(
                "34:33 not_here the action `by_a_stream` uses the fact `typed`, which is {tail}"
            ),
            format!(
                "35:32 not_here the action `by_a_chain` reaches the `let` `head`, which uses the fact `input`, and that is {tail}"
            ),
            format!(
                "36:40 not_here the action `by_a_used_function` uses the fact `input` by `lib.first_typed`, which is {tail}"
            ),
            format!(
                "37:28 not_here the action `lib.asks` uses or reaches the fact `input`, which is {tail}"
            ),
        ]
    );
}

#[test]
fn the_two_words_stand_on_a_call_for_each_element() {
    let on_a_for = |word: &str| {
        refused(&format!(
            "action main() {{\n  for k in [1] {word} 2 {{ say \"x\" }}\n}}\n"
        ))
    };
    for word in ["parallel", "concurrent"] {
        assert_eq!(
            on_a_for(word),
            [
                "2:3 syntax the list of a call is said with `each`: a `for` begins a loop with a block [each]"
            ]
        );
    }
    // One of the two, and each is a name elsewhere.
    let both = "action main() {\n  say \"x\" each k in [1] parallel 2 concurrent 2\n}\n";
    assert_eq!(refused(both).len(), 1);
    let names = "action main() {\n  let parallel = 1\n  let concurrent = parallel + 1\n  say f\"{concurrent}\"\n}\n";
    assert_eq!(refused(names), Vec::<String>::new());
}

/// Does a use where each call of it is answered only once the run waits, and gives
/// the most calls that were open at a time.
fn most_open_inside(loaded: &Loaded, of: UseApart) -> usize {
    let mut desk = Desk::default();
    let zone = Ahead(0);
    let mut run = loaded.start_apart(of).expect("the action of the use");
    let mut open = Vec::new();
    let mut most = 0;
    let mut needs = run.go(None, &mut desk, &zone);
    loop {
        needs = match needs {
            Needs::Call { id, .. } => {
                open.push(id);
                most = most.max(open.len());
                run.go(None, &mut desk, &zone)
            }
            Needs::Answers => {
                let id = open.remove(0);
                run.go(Some((id, Reply::Gave(Value::None))), &mut desk, &zone)
            }
            Needs::Done(_) => return most,
            other => panic!("a use that is apart came to {other:?}"),
        };
    }
}

#[test]
fn the_uses_inside_a_use_apart_have_its_share_of_the_place() {
    // The place lets 64 uses go on at a time. The uses apart of a call whose action
    // has uses of its own side by side have that among them: as many as the call
    // says go on at a time, held to what the host does at a time and to the place.
    // Each of the two uses here has 40 calls that it would make at a time.
    for (said, host, inside) in [
        (4, 64, 16),
        (3, 64, 21),
        (2, 64, 32),
        (1, 64, 40),
        (64, 64, 1),
        (1000, 64, 1),
        (8, 1000, 8),
        // A host that does fewer at a time than the call says: its uses have more.
        (64, 4, 16),
        (64, 1, 40),
    ] {
        let source = format!(
            r#"
action main() {{
  outer k each k in range(2) parallel {said}
}}
action outer(k: int) {{
  say f"{{k}}.{{j}}" each j in range(40) concurrent 40
}}
"#
        );
        let loaded = loaded_at(&source, "");
        let mut run = loaded.start("main", Record::default()).expect("main");
        run.apart(host);
        let Needs::Use { of, .. } = run.go(None, &mut Desk::default(), &Ahead(0)) else {
            panic!("a use")
        };
        assert_eq!(
            most_open_inside(&loaded, of),
            inside,
            "`parallel {said}` with a host of {host}"
        );
    }
}

#[test]
fn a_use_apart_with_no_uses_side_by_side_inside_it_counts_as_one() {
    // Four branches that take turns in the run, each with a call of four uses apart.
    // The action of those uses has no call with `concurrent` or `parallel`, and
    // reaches none: a use of it needs no room, so all sixteen go on at a time,
    // whatever number each call says.
    let branches = |leaf: &str| {
        format!(
            r#"
action main() {{
  branch b each b in range(4) concurrent 4 as sums
  return sums
}}
action branch(b: int) {{
  leaf b * 10 + x each x in range(4) parallel 4 as got
  return sum(got)
}}
{leaf}
"#
        )
    };
    let plain = branches("action leaf(n: int) {\n  return n\n}");
    for latest in [false, true] {
        let ran = ran(&plain, 64, latest);
        assert_eq!(ran.how, "done [6, 46, 86, 126]");
        assert_eq!((ran.handed, ran.most_open), (16, 16));
    }
    // An action that has such a call, itself or through one that it uses, also in
    // a block inside a block, has a share: 16 of the 64 for each use of a call with
    // `parallel 4`, so four go on at a time.
    for leaf in [
        "action leaf(n: int) {\n  say \"x\" each j in range(2) concurrent 2\n  return n\n}",
        "action leaf(n: int) {\n  if n >= 0 { for j in [1] { defer { say \"x\" each j in range(2) parallel 2 } } }\n  return n\n}",
        "action leaf(n: int) {\n  inner n as got\n  return got\n}\naction inner(n: int) {\n  deepest n as got\n  return got\n}\naction deepest(n: int) {\n  say \"x\" each j in range(2) concurrent 2\n  return n\n}",
    ] {
        let ran = ran(&branches(leaf), 64, false);
        assert_eq!(ran.how, "done [6, 46, 86, 126]", "{leaf}");
        assert_eq!((ran.handed, ran.most_open), (16, 4), "{leaf}");
    }
    // So has an action that reaches such a call in a file that its file uses, and
    // an action of that file which reaches none counts as one.
    let used = |action: &str| {
        format!(
            "use \"lib.cotl\" as lib\n{}",
            branches(&format!(
                "action leaf(n: int) {{\n  lib.{action} n as got\n  return n\n}}"
            ))
        )
    };
    let through = ran(&used("spread"), 64, false);
    assert_eq!((through.handed, through.most_open), (16, 4));
    let through = ran(&used("plain"), 64, false);
    assert_eq!((through.handed, through.most_open), (16, 16));
    // A call for each element that says neither word does its uses one after
    // another, and needs no room.
    let in_turn = "action leaf(n: int) {\n  say \"x\" each j in range(2)\n  return n\n}";
    let ran = ran(&branches(in_turn), 64, false);
    assert_eq!((ran.handed, ran.most_open), (16, 16));
}

#[test]
fn calls_with_parallel_in_uses_that_take_turns_share_what_the_host_does() {
    let source = r#"
action main() {
  branch b each b in range(8) concurrent 8 as sums
  return sums
}
action branch(b: int) {
  leaf b * 10 + x each x in range(8) parallel 8 as got
  return sum(got)
}
action leaf(n: int) {
  return n
}
"#;
    for (most, latest) in [(1, false), (8, true), (16, false), (64, true)] {
        let ran = ran(source, most, latest);
        assert_eq!(ran.how, "done [28, 108, 188, 268, 348, 428, 508, 588]");
        assert_eq!(ran.handed, 64);
        // A use of `leaf` counts as one, so as many go on as the host does at a
        // time: the eight calls ask for 64 between them.
        assert_eq!(ran.most_open, most as usize);
    }
}

/// What a deferred step does stays in the run: a call with `parallel` in a `defer`
/// hands no use to the host, so that a host which ends the run lets that `defer` go
/// on where it is, and ends the uses that it does apart. Its calls say that a step
/// that was put off makes them.
#[test]
fn a_call_in_a_defer_hands_no_use_to_the_host() {
    let source = r#"
action main() {
  defer { note k each k in [1, 2] parallel 2 }
  note 0 each one in [1] parallel 1
  say "now"
}
action note(k: int) {
  say f"k{k}"
}
"#;
    let loaded = loaded_at(source, "");
    let elsewhere = loaded_at(source, "");
    let mut desk = Desk::default();
    let zone = Ahead(0);
    let mut run = loaded.start("main", Record::default()).expect("main");
    run.apart(8);
    let mut marks: Vec<(String, bool)> = Vec::new();
    let mut mark = |args: &Record, deferred: bool| {
        let Some(Value::Text(text)) = args.get_str("text") else {
            panic!("no text");
        };
        marks.push((text.as_str().to_owned(), deferred));
    };
    let mut open: Vec<(u32, UseApart)> = Vec::new();
    let mut handed = 0;
    let mut needs = run.go(None, &mut desk, &zone);
    loop {
        needs = match needs {
            Needs::Call {
                id, args, deferred, ..
            } => {
                mark(&args, deferred);
                run.go(Some((id, Reply::Gave(Value::None))), &mut desk, &zone)
            }
            Needs::Use { id, of, .. } => {
                handed += 1;
                open.push((id, of));
                run.go(None, &mut desk, &zone)
            }
            Needs::Answers => {
                let (id, of) = open.remove(0);
                // The use as bytes, where the files were loaded once more.
                let mut bytes = Vec::new();
                of.write(&mut bytes);
                let of = UseApart::read(&mut bytes.as_slice()).expect("a use");
                let mut apart = elsewhere.start_apart(of).expect("the action of the use");
                let mut inner = apart.go(None, &mut desk, &zone);
                let reply = loop {
                    inner = match inner {
                        Needs::Call {
                            id, args, deferred, ..
                        } => {
                            mark(&args, deferred);
                            apart.go(Some((id, Reply::Gave(Value::None))), &mut desk, &zone)
                        }
                        Needs::Done(value) => break Reply::Gave(value),
                        other => panic!("a use that is apart came to {other:?}"),
                    };
                };
                run.go(Some((id, reply)), &mut desk, &zone)
            }
            ended => {
                assert_eq!(how(&ended), "done none");
                break;
            }
        };
    }
    // The use of the step that was not put off is handed over, and no other.
    assert_eq!(handed, 1);
    let wanted = [("k0", false), ("now", false), ("k1", true), ("k2", true)];
    let wanted: Vec<(String, bool)> = wanted
        .iter()
        .map(|(text, deferred)| ((*text).to_owned(), *deferred))
        .collect();
    assert_eq!(marks, wanted);
}

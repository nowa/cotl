//! Runs of actions that the host starts, and runs that it stops one by one.

use cotl_core::{Duration, Value};
use cotl_rules::{End, NotStarted, Rules, Start};

use super::world::{Made, World, world};

/// A wait that a host does for someone, and what comes of it.
const WAITS: &str =
    "action tell_when(who, after: duration) {\n  wait after\n  return f\"{who} may go\"\n}";

fn none() -> cotl_core::Fallible<Value> {
    Ok(Value::None)
}

#[test]
fn an_action_that_the_host_starts_goes_on_as_a_run_and_says_what_it_gave() {
    let mut w = world(
        "on came { note \"rule\" }\naction greet(who, times: int = 1) {\n  ask.name who as name\n  note f\"{name} {times}\"\n  return {to: name}.to\n}",
    );
    assert_eq!(w.rules.rules().len(), 1);
    assert_eq!(
        w.starts("greet", "{who: \"Ada\"}", "first"),
        ["run 1 of rule 1 begins for first", "1: ask.name Ada"]
    );
    assert_eq!(w.ended(1, Ok(Value::text("ADA"))), ["2: note ADA 1"]);
    // An event that comes meanwhile sets the rule off as ever.
    let rule = ["run 2 of rule 0 begins", "3: note rule"];
    assert_eq!(w.event("came", ""), rule);
    assert_eq!(w.ended(2, none()), ["run 1 done: ADA"]);
    assert_eq!(w.ended(3, none()), ["run 2 done"]);
}

/// The list has an action once, however often it was started, and the rules where they were.
#[test]
fn an_action_has_one_place_behind_the_rules() {
    let mut w = world(
        "action a() { note \"a\" }\non came { note \"rule\" }\n\naction b() { return 2 }\naction _c() { note \"c\" }",
    );
    for round in 0..1000 {
        w.starts("a", "", "");
        assert_eq!(w.rules.rules().len(), if round == 0 { 2 } else { 3 });
        w.starts("b", "", "");
        assert_eq!(w.rules.rules().len(), 3);
    }
    let told: Vec<_> = w.rules.rules().iter().collect();
    let of = |at: usize| (told[at].action.as_deref(), told[at].head.line);
    assert_eq!(
        [of(0), of(1), of(2)],
        [(None, 2), (Some("a"), 1), (Some("b"), 4)]
    );
    assert_eq!(
        (&*told[2].file, &*told[2].head.said),
        ("house.cotl", "action b")
    );
    assert!(told[1].head.events.is_empty());
    // An event that a host says is for the place of an action is for none.
    assert_eq!(w.event_for("came", "", Some(vec![1, 2])), [""; 0]);
}

#[test]
fn what_cannot_be_started_is_told_at_once_and_begins_nothing() {
    let mut w = world("action a(n: int) { note f\"{n}\" }\naction _b() { note \"b\" }");
    let now = w.made.now();
    let args = cotl_core::Record::default;
    let started = |rules: &mut Rules, file: &str, action: &str| {
        let why = rules.start(Start::new(file, action, args()), now);
        why.expect_err("not started").to_string()
    };
    let told = started(&mut w.rules, "other.cotl", "a");
    assert_eq!(told, "no file was given under the name other.cotl");
    // One whose name begins with `_` is the file's own.
    for action in ["b", "_b", "came"] {
        let told = started(&mut w.rules, "house.cotl", action);
        assert_eq!(told, format!("house.cotl gives no action `{action}`"));
    }
    assert_eq!(w.says(), [""; 0]);
    assert!(w.rules.rules().is_empty());

    // Arguments are held to the action as its run begins, and no step is done.
    for (args, why) in [
        ("{n: \"x\"}", "`n` of `a` takes an int, and this is a text"),
        ("", "`a` needs `n`"),
        ("{n: 1, m: 2}", "`a` takes no `m`"),
    ] {
        let said = w.starts("a", args, "x");
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(said[1].contains("failed: bad_arguments"), "{}", said[1]);
        assert!(
            said[1].contains(why.split('`').nth(1).unwrap()),
            "{}",
            said[1]
        );
    }

    w.end(End::All);
    let told = w.starts_only("a", "{n: 1}", "").expect_err("the host ends");
    assert_eq!(told, NotStarted::Ends);
    assert!(w.rules.is_over());
}

/// Any number of runs of one action go on, each with what it was given.
#[test]
fn runs_of_one_action_go_on_beside_one_another() {
    let mut w = world(WAITS);
    for n in 1..=50 {
        let args = format!("{{who: \"{n}\", after: {}s}}", 100 - n);
        let said = w.starts("tell_when", &args, &format!("w{n}"));
        assert_eq!(said[0], format!("run {n} of rule 0 begins for w{n}"));
    }
    let said = w.after(100.0);
    let ended: Vec<_> = said.iter().filter(|line| line.starts_with("run")).collect();
    assert_eq!(ended.len(), 50);
    assert_eq!(*ended[0], "run 50 done: 50 may go");
    assert_eq!(*ended[49], "run 1 done: 1 may go");
}

/// The next host knows whose run goes on by what this one called it, since the numbers
/// begin anew.
#[test]
fn a_run_that_waits_is_there_when_the_host_starts_again_under_the_name_of_its_host() {
    let rules = "on came { wait 1h; note \"rule\" }\naction tell_when(who, after: duration) {\n  wait after\n  return f\"{who} may go\"\n}\naction other() { wait 1h }";
    let mut w = world(rules);
    w.starts("other", "", "");
    w.starts("tell_when", "{who: \"Ada\", after: 30m}", "ada");
    w.event("came", "");
    w.starts("tell_when", "{who: \"Bob\", after: 20m}", "bob");
    w.starts("tell_when", "{who: \"Cy\", after: 0s}", "cy");
    assert_eq!(w.rules.rules().len(), 3);
    let mut again = w.starts_again(600.0, |_| {}).expect("the rules");
    // Each action has its place in the order in which the runs stand.
    assert_eq!(
        again.says(),
        [
            "run 1 of rule 1 goes on",
            "run 2 of rule 2 goes on for ada",
            "run 3 of rule 0 goes on",
            "run 4 of rule 2 goes on for bob"
        ]
    );
    let actions = again
        .rules
        .rules()
        .iter()
        .map(|rule| rule.action.as_deref());
    assert_eq!(
        actions.collect::<Vec<_>>(),
        [None, Some("other"), Some("tell_when")]
    );
    assert_eq!(
        again.after(600.0),
        ["run 4 done: Bob may go", "keep house.cotl"]
    );
    // Also at the host after that one.
    let mut third = again.starts_again(60.0, |_| {}).expect("the rules");
    assert!(
        third
            .says()
            .contains(&"run 2 of rule 2 goes on for ada".to_owned())
    );
    let said = third.after(600.0);
    assert!(
        said.contains(&"run 2 done: Ada may go".to_owned()),
        "{said:?}"
    );
}

/// Of a run that does not go on the host is told under its own name for it, so that it can
/// tell whoever waits.
#[test]
fn a_run_that_is_let_go_is_told_by_the_name_of_its_host() {
    let mut w = world(WAITS);
    w.starts("tell_when", "{who: \"Ada\", after: 30m}", "ada");
    let other = |text: &str| {
        let text = text.to_owned();
        w.starts_again(1.0, move |made| made.files[0].1 = text)
    };
    let mut changed = other(&format!("{WAITS}\n# another text")).expect("the rules");
    let said = changed.says();
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(
        said[0].starts_with("let go house.cotl:None for ada: "),
        "{}",
        said[0]
    );
    assert_eq!(said[1], "keep house.cotl");
    assert!(changed.rules.rules().is_empty());
}

/// What the host calls a run is kept with it, and counts toward what the place keeps.
#[test]
fn the_name_of_a_run_counts_toward_what_is_kept() {
    let made = |kept: u64| {
        let mut made = Made::of(WAITS);
        made.place = format!(
            r#"{{"place": "test", "level": 2, "packs": ["t", "clock"], "keeps": true, "units": 100000, "calls": 1000, "limits": {{"kept": {kept}}}}}"#
        );
        made.starts().expect("the rules")
    };
    let args = "{who: \"Ada\", after: 30m}";
    let mut w = made(2000);
    assert_eq!(w.starts("tell_when", args, "ada").len(), 2);
    let said = w.starts("tell_when", args, &"x".repeat(2000));
    assert_eq!(said.len(), 2);
    assert!(said[1].contains("failed: limit"), "{}", said[1]);
}

/// A call that outlasts the host is one for an action as well.
#[test]
fn an_action_waits_for_a_call_that_outlasts_the_host() {
    let mut w = world("action build(what) { ask.name what as gave; return gave }");
    w.outlasts("ask.name");
    assert_eq!(
        w.starts("build", "{what: \"site\"}", "job 7"),
        [
            "run 1 of rule 0 begins for job 7",
            "keep house.cotl",
            "1: ask.name site [house.cotl#1]"
        ]
    );
    let mut again = w.starts_again(60.0, |_| {}).expect("the rules");
    assert_eq!(
        again.says(),
        [
            "run 1 of rule 0 goes on for job 7",
            "1: run 1 awaits ask.name site [house.cotl#1]"
        ]
    );
    assert_eq!(
        again.ended(1, Ok(Value::text("built")))[0],
        "run 1 done: built"
    );
    // One whose call the host does not know any more is let go by its name.
    let mut gone = w.starts_again(60.0, |_| {}).expect("the rules");
    gone.nothing_outlasts();
    let said = gone.says();
    assert!(
        said[0].starts_with("let go house.cotl:Some(1) for job 7: "),
        "{said:?}"
    );
}

#[test]
fn a_run_that_is_stopped_leaves_its_blocks_with_their_deferred_steps() {
    let mut w =
        world("action a(n) {\n  defer { note f\"out {n}\" }\n  ask.name n as gave\n  note gave\n}");
    w.starts("a", "{n: \"1\"}", "");
    w.starts("a", "{n: \"2\"}", "");
    assert_eq!(w.stops(1), ["give up 1", "3: note out 1 (deferred)"]);
    // What was given up is passed over, a second word changes nothing, and the other run
    // goes on.
    assert_eq!(w.ended(1, Ok(Value::text("late"))), [""; 0]);
    assert_eq!(w.stops(1), [""; 0]);
    assert_eq!(w.ended(2, Ok(Value::text("b"))), ["4: note b"]);
    assert_eq!(w.ended(3, none()), ["run 1 stopped"]);
    assert_eq!(w.ended(4, none()), ["5: note out 2 (deferred)"]);
    assert_eq!(w.ended(5, none()), ["run 2 done"]);
    // A number of no run is passed over.
    for run in [1, 2, 99] {
        assert_eq!(w.stops(run), [""; 0]);
    }
}

/// A run of a rule is stopped by the same word, and what waits for its end begins.
#[test]
fn a_run_of_a_rule_is_stopped_and_the_next_of_its_queue_begins() {
    let mut w = world("on came mode queue 2 { wait 1h; note f\"{event.n}\" }");
    w.event("came", "{n: 1}");
    w.event("came", "{n: 2}");
    let said = w.stops(1);
    assert_eq!(
        said,
        ["run 1 stopped", "run 2 of rule 0 begins", "keep house.cotl"]
    );
    let mut again = w.starts_again(3600.0, |_| {}).expect("the rules");
    assert!(again.after(0.0).contains(&"1: note 2".to_owned()));
}

/// A stopped run stands in no state any more, one that was read with its call among them.
#[test]
fn a_run_that_was_read_is_stopped_before_and_after_its_call_is_said() {
    let mut w = world("action a() { defer { note \"out\" }; ask.name \"x\" as gave; note gave }");
    w.outlasts("ask.name");
    w.starts("a", "", "me");
    for said_before in [false, true] {
        let mut again = w.starts_again(1.0, |_| {}).expect("the rules");
        let mut said = Vec::new();
        if said_before {
            said.extend(again.says());
        }
        said.extend(again.stops(1));
        // What the host was not told of yet it is not told to give up.
        let mut told = vec!["run 1 of rule 0 goes on for me"];
        if said_before {
            told.extend(["1: run 1 awaits ask.name x [house.cotl#1]", "give up 1"]);
        }
        told.extend(["keep house.cotl", "2: note out (deferred)"]);
        assert_eq!(said, told);
        assert_eq!(again.ended(2, none()), ["run 1 stopped"]);
        let mut third = again.starts_again(1.0, |_| {}).expect("the rules");
        assert_eq!(third.says(), [""; 0]);
    }
}

/// What the host tells together is taken in its order: a start and a stop, answers of other
/// runs before and after, and the answer to a deferred call of the run that is stopped.
#[test]
fn starts_and_stops_that_come_together_with_answers_are_taken_in_their_order() {
    let mut w = world(WAITS);
    let run = w
        .starts_only("tell_when", "{who: \"Ada\", after: 1s}", "")
        .expect("started");
    let now = w.made.now();
    w.rules.stop(run, now);
    assert_eq!(w.says(), ["run 1 of rule 0 begins", "run 1 stopped"]);

    let text = "action a(n) {\n  if true { defer { ask.name n as gave; note f\"put off {gave}\" } }\n  note f\"behind {n}\"\n}\naction b(n) { ask.name n as gave; note gave }";
    for order in [
        ["stop", "one", "two"],
        ["one", "stop", "two"],
        ["two", "one", "stop"],
        ["two", "stop", "one"],
    ] {
        let mut w = world(text);
        w.starts("a", "{n: \"1\"}", "");
        w.starts("b", "{n: \"2\"}", "");
        for told in order {
            match told {
                "stop" => w.rules.stop(1, now),
                "one" => w.rules.call_ended(1, Ok(Value::text("one")), now),
                _ => w.rules.call_ended(2, Ok(Value::text("two")), now),
            }
        }
        let mut said = w.says();
        said.sort_by_key(|line| line.split(": ").nth(1).map(str::to_owned));
        assert_eq!(said.len(), 2, "{order:?} {said:?}");
        assert!(
            said[0].ends_with("note put off one (deferred)"),
            "{order:?} {said:?}"
        );
        assert!(said[1].ends_with("note two"), "{order:?} {said:?}");
        let number = said[0]
            .split(':')
            .next()
            .and_then(|n| n.parse().ok())
            .expect("a number");
        // No step behind the block of the run that was stopped is done.
        assert_eq!(w.ended(number, none()), ["run 1 stopped"], "{order:?}");
    }
}

/// What the host tells one after another is worked through one after another, a stop among
/// the answers.
#[test]
fn a_stop_has_its_place_among_the_answers() {
    let mut w = world("action a(n) { ask.name n as gave; note f\"{gave}\" }");
    for n in 1..=4 {
        w.starts("a", &format!("{{n: \"{n}\"}}"), "");
    }
    let now = w.made.now();
    let gave = |n: u64| Ok(Value::text(format!("gave {n}")));
    w.rules.call_ended(2, gave(2), now);
    w.rules.stop(1, now);
    w.rules.call_ended(3, gave(3), now);
    // The answer that came before the stop of its run is of what the run gives up.
    w.rules.call_ended(4, gave(4), now);
    w.rules.stop(4, now);
    w.rules.stop(3, now);
    w.rules.call_ended(3, gave(3), now);
    assert_eq!(
        w.says(),
        [
            "give up 1",
            "5: note gave 2",
            "run 1 stopped",
            "run 4 stopped",
            "run 3 stopped"
        ]
    );
    assert_eq!(w.ended(5, none()), ["run 2 done"]);

    // The one answer that was told before the stop is gone with it, and the next is taken.
    w.starts("a", "{n: \"5\"}", "");
    w.starts("a", "{n: \"6\"}", "");
    w.rules.call_ended(6, gave(5), now);
    w.rules.stop(5, now);
    w.rules.call_ended(7, gave(6), now);
    assert_eq!(w.says(), ["run 5 stopped", "8: note gave 6"]);
}

/// Where a deferred step of a run that is stopped fails, the run ends with that failure: the
/// host is to know that something was not tidied up.
#[test]
fn a_run_that_is_stopped_ends_with_the_failure_of_its_deferred_step() {
    let mut w = world(
        "action a() {\n  defer { ask.name \"1\" as gave }\n  ask.name \"2\" as gave\n}\naction b() {\n  defer { fail \"left as it was\" }\n  wait 1h\n}",
    );
    w.starts("a", "", "");
    let now = w.made.now();
    w.rules.stop(1, now);
    assert_eq!(w.says(), ["give up 1", "2: ask.name 1 (deferred)"]);
    let gone = cotl_core::Failure::new(cotl_core::FailureCode::Failed, "gone");
    assert_eq!(w.ended(2, Err(gone)), ["run 1 failed: failed: gone"]);

    w.starts("b", "", "");
    w.rules.stop(2, now);
    assert_eq!(
        w.says(),
        ["run 2 failed: failed: left as it was", "keep house.cotl"]
    );
}

/// A run that was stopped is told so before it has the answer to its deferred call, also
/// where the host has begun to work through what it told and tells more.
#[test]
fn a_stopped_run_is_ended_before_it_has_a_later_answer() {
    let mut w = world(
        "action a() {\n  if true { defer { ask.name \"1\" as gave; note f\"put off {gave}\" } }\n  note \"behind\"\n}\naction b() { ask.name \"2\" as gave; note gave }",
    );
    w.starts("a", "", "");
    w.starts("b", "", "");
    let now = w.made.now();
    w.rules.call_ended(2, Ok(Value::text("two")), now);
    w.rules.stop(1, now);
    w.starts_only("b", "", "").expect("started");
    assert_eq!(w.next().as_deref(), Some("run 3 of rule 1 begins"));
    w.rules.call_ended(1, Ok(Value::text("one")), now);
    let mut said = w.says();
    said.sort();
    assert_eq!(
        said,
        [
            "3: note two",
            "4: note put off one (deferred)",
            "5: ask.name 2"
        ]
    );
    assert_eq!(w.ended(4, none()), ["run 1 stopped"]);
}

/// A stop says the time as well, also one of a run that is over.
#[test]
fn what_is_due_by_the_time_of_a_stop_is_done() {
    let mut w = world("on came { wait 2s; note \"on time\" }");
    w.event("came", "");
    w.later(3.0);
    assert_eq!(w.stops(99), ["keep house.cotl", "1: note on time"]);

    // It is done after what the host told, where an answer went with its run too.
    let mut w = world(
        "on came { wait 2s; note \"on time\" }\naction a(n) { ask.name n as gave; note gave }",
    );
    w.event("came", "");
    for n in 1..=3 {
        w.starts("a", &format!("{{n: \"{n}\"}}"), "");
    }
    w.later(3.0);
    let now = w.made.now();
    for number in 1..=3 {
        w.rules.call_ended(number, Ok(Value::text("late")), now);
    }
    for run in 2..=4 {
        w.rules.stop(run, now);
    }
    let ended = ["run 2 stopped", "run 3 stopped", "run 4 stopped"];
    let said = w.says();
    assert_eq!(said[..3], ended);
    assert_eq!(said[3..], ["keep house.cotl", "4: note on time"]);
}

/// A run that was started ends with its host as the others do.
#[test]
fn a_run_that_was_started_ends_with_the_host() {
    let text = "action a() { defer { note \"out\" }; note \"in\"; wait 1h }";
    let mut w = world(text);
    w.starts("a", "", "");
    assert_eq!(w.end(End::All), ["give up 1", "2: note out (deferred)"]);
    assert_eq!(w.ended(2, none()), ["run 1 stopped"]);
    assert!(w.rules.is_over());
    // One that waits stands in the state.
    let mut w = world(text);
    w.gives("note", none());
    w.starts("a", "", "a");
    assert_eq!(w.end(End::AsTheyWait), ["run 1 stands"]);
    let mut again = w.starts_again(1.0, |_| {}).expect("the rules");
    assert_eq!(again.says(), ["run 1 of rule 0 goes on for a"]);
    // One that has not had its turn yet is let go where it stands, with its end said.
    let mut w = world(text);
    w.starts_only("a", "", "").expect("started");
    assert_eq!(
        w.end(End::AtOnce),
        ["run 1 of rule 0 begins", "run 1 stopped"]
    );
    assert!(w.rules.is_over());
}

/// What was due before an action was started is done before its first step.
#[test]
fn what_was_due_before_a_start_is_done_first() {
    let mut w = world("on came { wait 2s; note \"rule\" }\naction a() { note \"action\" }");
    w.event("came", "");
    w.later(3.0);
    assert_eq!(
        w.starts("a", "", ""),
        [
            "run 2 of rule 1 begins",
            "keep house.cotl",
            "1: note rule",
            "2: note action"
        ]
    );
    assert_eq!(w.rules.wake_at(), None::<Duration>);
}

/// A version that knew no actions among its runs had no name for them in a state either: a
/// run of an action that the file no longer gives, or has for itself alone, is let go.
#[test]
fn a_run_of_an_action_that_the_file_does_not_give_is_let_go() {
    let mut w = world(WAITS);
    w.starts("tell_when", "{who: \"Ada\", after: 30m}", "ada");
    let again = w.starts_again(1.0, |made| {
        let state = made.states.get_mut("house.cotl").expect("a state");
        let bytes = state.as_mut().expect("bytes");
        let (from, to) = (b"tell_when", b"tell_whom");
        let at = bytes
            .windows(9)
            .position(|part| part == from)
            .expect("the name");
        bytes[at..at + 9].copy_from_slice(to);
    });
    let mut again: World = again.expect("the rules");
    let said = again.says();
    assert!(
        said[0].starts_with("let go house.cotl:None for ada: "),
        "{said:?}"
    );
}

/// Actions that wait in every way in which a run is kept, each with what it gives.
const EACH_WAIT: &str = r#"keep seen = 0

action waits(n) {
  note f"one {n}"
  wait 10s
  note f"two {n}"
  return f"waited {n}"
}

action until(n) {
  wait until seen >= 3 up to 40s else { note f"late {n}" }
  return f"until {n}"
}

action calls(n) {
  ask.name n as gave
  note f"told {gave} {n}"
  return f"{gave} {n}"
}

action tries(n) {
  ask.name f"fails {n}" retry 2 wait 15s as gave else { return f"{failed.code} {n}" }
  return gave
}

action inside(n) {
  let sum = 0
  for i in [1, 2, 3] {
    waits f"{n}.{i}" as gave
    set sum += i
    set seen += 1
  }
  _more n=n sum=sum as text
  return text
}

action _more(n, sum: int) {
  defer { note f"out {n}" }
  let left = sum
  for i in [1, 2] {
    wait 5s
    set left = left - i
  }
  return f"inside {n} {left}"
}
"#;

/// What befalls the runs at a moment.
enum Now {
    /// They go on.
    Nothing,
    /// The host is let go, and another starts so many seconds later.
    Again(f64),
    /// The host stops the run that it calls by this number.
    Stop(usize),
}

/// Lets the runs go on to their ends, with what `befalls` says at each moment at which they
/// wait. Gives what each run did and gave, by the name of its host.
fn to_their_ends(befalls: &mut dyn FnMut() -> Now) -> Vec<Vec<String>> {
    let mut w = world(EACH_WAIT);
    w.outlasts("ask.name").gives("note", none());
    let names = ["waits", "until", "calls", "tries", "inside", "waits"];
    let mut did: Vec<Vec<String>> = vec![Vec::new(); names.len()];
    // The number of a call that is open, with what it asks.
    let mut open: Vec<(u64, String)> = Vec::new();
    let mut said = Vec::new();
    for (at, name) in names.iter().enumerate() {
        said.extend(w.starts(name, &format!("{{n: \"{at}\"}}"), &at.to_string()));
    }
    let mut runs = std::collections::BTreeMap::new();
    for round in 0.. {
        assert!(round < 1000, "the runs come to an end");
        for line in std::mem::take(&mut said) {
            let words: Vec<&str> = line.split(' ').collect();
            if let Some(at) = line.find(" for ") {
                runs.insert(
                    words[1].to_owned(),
                    line[at + 5..].parse::<usize>().unwrap(),
                );
            } else if words[0] == "run" {
                did[runs[words[1]]].push(words[2..].join(" "));
            } else if words[0] == "give" {
                open.retain(|(number, _)| number.to_string() != words[2]);
            } else if line.contains("ask.name") {
                let asked = &line[line.find("ask.name ").unwrap() + 9..line.find(" [").unwrap()];
                open.push((
                    words[0].trim_end_matches(':').parse().unwrap(),
                    asked.to_owned(),
                ));
            } else if words.get(1) == Some(&"note") {
                let of = words
                    .iter()
                    .rfind(|word| word.starts_with(|c: char| c.is_ascii_digit()));
                let of = of
                    .unwrap()
                    .split('.')
                    .next()
                    .unwrap()
                    .parse::<usize>()
                    .unwrap();
                did[of].push(words[2..].join(" "));
            }
        }
        if w.rules.wake_at().is_none() && open.is_empty() {
            break;
        }
        let befalls = befalls();
        if let Now::Stop(which) = befalls {
            let run = runs.iter().find(|(_, of)| **of == which);
            let run = run.expect("a run of that name").0.parse().unwrap();
            // A run that has ended is passed over.
            said.extend(w.stops(run));
        } else if let Now::Again(gone) = befalls {
            // What a call of the host before this one asked is asked for once more.
            open.clear();
            w = w.starts_again(gone, |_| {}).expect("the rules");
            runs.clear();
            said.extend(w.says());
        } else if let Some((number, asked)) = open.pop() {
            let how = match asked.strip_prefix("fails") {
                Some(_) => Err(super::failed("not now")),
                None => Ok(Value::text(asked.to_uppercase())),
            };
            said.extend(w.ended(number, how));
        } else {
            said.extend(w.after(1.0));
        }
    }
    did
}

/// Whenever its host is let go as it waits, a run comes to the same end with the same steps.
#[test]
fn a_run_ends_the_same_however_often_its_host_starts_again() {
    let whole = to_their_ends(&mut || Now::Nothing);
    let ends: Vec<&str> = whole
        .iter()
        .map(|did| did.last().unwrap().as_str())
        .collect();
    assert_eq!(
        ends,
        [
            "done: waited 0",
            "done: until 1",
            "done: 2 2",
            "done: refused 3",
            "done: inside 4 3",
            "done: waited 5"
        ]
    );
    assert_eq!(whole[4].len(), 8, "{:?}", whole[4]);
    // Once, at each moment at which the runs wait.
    for at in 0..90 {
        let mut round = 0;
        let mut once = || {
            round += 1;
            if round == at + 1 {
                Now::Again(0.5)
            } else {
                Now::Nothing
            }
        };
        assert_eq!(to_their_ends(&mut once), whole, "at {at}");
    }
    // Many times, by numbers that are the same each time.
    let mut number: u64 = 88_172_645_463_325_252;
    for go in 0..50 {
        let mut now_and_then = || {
            number ^= number << 13;
            number ^= number >> 7;
            number ^= number << 17;
            match number % 5 {
                0 | 1 => Now::Again((number >> 32) as f64 % 7.0 / 10.0),
                _ => Now::Nothing,
            }
        };
        assert_eq!(to_their_ends(&mut now_and_then), whole, "go {go}");
    }
}

/// Wherever a run is stopped, it does its deferred steps and no other, and the other runs do
/// what they do without that.
#[test]
fn a_run_that_is_stopped_anywhere_changes_no_other_run() {
    let whole = to_their_ends(&mut || Now::Nothing);
    for which in 0..whole.len() {
        let mut stopped = 0;
        for at in 0..60 {
            let mut round = 0;
            let mut once = || {
                round += 1;
                if round == at + 1 {
                    Now::Stop(which)
                } else {
                    Now::Nothing
                }
            };
            let did = to_their_ends(&mut once);
            for (other, did) in did.iter().enumerate().filter(|(other, _)| *other != which) {
                // The second run waits for what the fifth one counts.
                if (which, other) != (4, 1) {
                    assert_eq!(did, &whole[other], "run {other}, {which} stopped at {at}");
                }
            }
            let (last, steps) = did[which].split_last().expect("an end");
            if last != "stopped" {
                assert_eq!(did[which], whole[which], "{which} at {at}");
                continue;
            }
            stopped += 1;
            let out = steps
                .iter()
                .filter(|step| step.ends_with("(deferred)"))
                .count();
            let begun = steps.len() - out;
            assert_eq!(steps[..begun], whole[which][..begun], "{which} at {at}");
            assert!(
                steps[begun..].iter().all(|step| step.starts_with("out")),
                "{steps:?}"
            );
        }
        assert!(stopped > 0, "{which} is never stopped");
    }
}

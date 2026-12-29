//! Calls that outlast the host (RFC 0019, "The rules in a program of one's own"): their
//! tickets, the states that hold their runs, and what the next host is told.

use std::collections::BTreeMap;

use cotl_core::{Duration, Failure, FailureCode, Record, Sent, Value};
use cotl_rules::{End, NotRead, Unread};

use crate::world::{Made, World, world};

/// The rules, at a host of which every call of `ask.name` outlasts it.
fn asks(rules: &str) -> World {
    let mut w = world(rules);
    w.outlasts("ask.name");
    w
}

fn none(_: &mut Made) {}

const NAMED: &str = "on came {\n  ask.name as who\n  note who\n}";

#[test]
fn a_run_is_kept_before_its_call_is_said_and_the_next_host_is_told_of_it() {
    let mut w = asks(NAMED);
    assert_eq!(
        w.event("came", ""),
        [
            "run 1 of rule 0 begins",
            "keep house.cotl",
            "1: ask.name  [house.cotl#1]",
        ]
    );
    // It is told of once, and is not asked for anew.
    let mut again = w.starts_again(60.0, none).expect("the rules");
    assert_eq!(
        again.says(),
        [
            "run 1 of rule 0 goes on",
            "1: run 1 awaits ask.name  [house.cotl#1]",
        ]
    );
    assert_eq!(again.told(), [""; 0]);
    assert_eq!(again.rules.wake_at(), None);
    // The state is without the run before the next call begins, which ends with its host.
    assert_eq!(
        again.ended(1, Ok(Value::text("Ada"))),
        ["keep house.cotl", "2: note Ada"]
    );
    assert_eq!(again.ended(2, Ok(Value::None)), ["run 1 done"]);
    // A state that gave a ticket is never empty, and the next call has another.
    let mut third = again.starts_again(60.0, none).expect("the rules");
    assert_eq!(
        third.event("came", ""),
        [
            "run 1 of rule 0 begins",
            "keep house.cotl",
            "1: ask.name  [house.cotl#2]",
        ]
    );
}

#[test]
fn a_run_goes_from_one_such_call_to_the_next_in_one_state() {
    let mut w = asks(
        "keep n = 0\non came {\n  ask.name x each x in [1, 2] as all\n  set n = 1\n  ask.name\n}",
    );
    w.event("came", "");
    for number in 2..=3 {
        assert_eq!(
            w.ended(number - 1, Ok(Value::text("a"))),
            [
                "keep house.cotl".to_owned(),
                match number {
                    2 => "2: ask.name 2 [house.cotl#2]".to_owned(),
                    _ => "3: ask.name  [house.cotl#3]".to_owned(),
                }
            ]
        );
    }
}

/// A call that ends with its host, as every call did before there were tickets.
#[test]
fn a_call_has_no_ticket_where_its_run_is_not_kept() {
    let first = |w: &mut World, event: &str| {
        let said = w.event(event, "");
        let call = said.iter().find(|line| line.contains("ask.name"));
        (call.expect("a call").clone(), w.kept)
    };
    let plain = "on came { ask.name }";
    // The host says no.
    assert_eq!(first(&mut world(plain), "came"), ("1: ask.name ".into(), 0));
    // A deferred step, one beside another, one inside such a one, and one element beside
    // no other make it all the same.
    for steps in [
        "defer { ask.name }",
        "ask.name x each x in [1, 2] concurrent 2 as all",
        "ask.name x each x in [1] concurrent 1 as all",
        "asks x each x in [\"a\"] concurrent 2 as all",
    ] {
        let mut w = asks(&format!(
            "action asks(x) {{ ask.name x }}\non came {{ {steps} }}"
        ));
        let (call, kept) = first(&mut w, "came");
        assert!(!call.contains('['), "{steps}: {call}");
        assert_eq!(kept, 0, "{steps}");
    }
    // The event waits for the answer of the rule. Once it has one, the run is kept.
    let mut w = asks("on may { ask.name; ask.name; return allow() }");
    assert_eq!(first(&mut w, "may"), ("1: ask.name ".into(), 0));
    assert_eq!(w.after(5.0), ["answer 1: nothing (1 late)"]);
    let said = w.ended(1, Ok(Value::text("Ada")));
    assert_eq!(said[0], "keep house.cotl");
    assert!(said[1].starts_with("2: ask.name  [house.cotl:"), "{said:?}");
    // A place that keeps nothing.
    let mut made = Made::of(plain);
    made.place = made.place.replace(r#""keeps": true"#, r#""keeps": false"#);
    let mut w = made.starts().expect("the rules");
    w.outlasts("ask.name");
    assert_eq!(first(&mut w, "came"), ("1: ask.name ".into(), 0));
    // What is only worked out gives no state, so no call has a ticket.
    let mut made = Made::of(plain);
    made.worked_out = true;
    let mut w = made.starts().expect("the rules");
    w.outlasts("ask.name");
    assert_eq!(first(&mut w, "came"), ("1: ask.name ".into(), 0));
}

#[test]
fn a_run_for_which_the_host_holds_something_is_not_kept_at_a_call() {
    let mut w = asks("on came {\n  note \"a\"\n  ask.name\n  ask.name\n}");
    w.event("came", "");
    w.rules.holds(1, true);
    assert_eq!(w.ended(1, Ok(Value::None)), ["2: ask.name "]);
    w.rules.holds(1, false);
    let said = w.ended(2, Ok(Value::text("Ada")));
    assert_eq!(said, ["keep house.cotl", "3: ask.name  [house.cotl#1]"]);
    // Said while the run waits: the next state is without it, and the call goes on.
    w.rules.holds(1, true);
    assert_eq!(w.says(), ["keep house.cotl"]);
    let mut again = w.starts_again(0.0, none).expect("the rules");
    assert_eq!(again.says(), [""; 0]);
    assert_eq!(w.ended(3, Ok(Value::text("Ada"))), ["run 1 done"]);
}

#[test]
fn a_call_whose_run_could_not_be_kept_is_taken_back() {
    let rules = "on came {\n  ask.name retry 3 else { note failed.message }\n  ask.name\n}";
    let mut made = Made::of(rules);
    let shed = "keep n = 0\non went { set n = 1 }";
    made.files.push(("shed.cotl".to_owned(), shed.to_owned()));
    let mut w = made.starts().expect("the rules");
    w.outlasts("ask.name");
    let goes_to_the_state = |w: &mut World| {
        while let Some(line) = w.next() {
            if line == "keep house.cotl" {
                return;
            }
        }
        panic!("no state is given");
    };
    let now = w.made.now();
    let came = crate::world::occurrence("came", "", None);
    w.rules.event(came, now).expect("an event of the place");
    goes_to_the_state(&mut w);
    // The call is never said, and what is `refused` is not tried again.
    let message = "the action was not begun, since the host could not keep the run";
    assert_eq!(
        w.not_kept("house.cotl"),
        ["keep house.cotl".to_owned(), format!("2: note {message}")]
    );
    // The state of another file has nothing to do with the call.
    let now = w.made.now();
    w.rules.call_ended(2, Ok(Value::None), now);
    goes_to_the_state(&mut w);
    assert_eq!(w.not_kept("shed.cotl"), ["3: ask.name  [house.cotl#2]"]);
}

#[test]
fn a_run_that_is_more_than_the_place_keeps_fails_at_its_call() {
    let mut made = Made::of("on came { ask.name else { note \"else\" } }");
    let place = r#""limits": {"kept": 60}, "calls""#;
    made.place = made.place.replace(r#""calls""#, place);
    let mut w = made.starts().expect("the rules");
    w.outlasts("ask.name");
    let said = w.event("came", "");
    let failed = "run 1 failed: limit: with this run that waits, what is kept for the file would be more than the 60 bytes that the place keeps for a file";
    assert_eq!(said[1], failed, "{said:?}");
    // No ticket was given, so there is no state, and none in a newer form.
    assert_eq!((said.len(), w.kept), (2, 0), "{said:?}");
}

#[test]
fn the_end_of_the_host_leaves_a_call_with_a_ticket_to_the_next() {
    let rules = "on came {\n  defer { note \"out\" }\n  ask.name as who\n  note who\n}";
    // The host has begun the call: it is not given up, and is said to the next host.
    for how in [End::AsTheyWait, End::WaitingStand] {
        let mut w = asks(rules);
        w.event("came", "");
        assert_eq!(w.end(how), ["run 1 stands"]);
        assert!(w.rules.is_over());
        assert_eq!(w.ended(1, Ok(Value::text("Ada"))), [""; 0]);
        let mut again = w.starts_again(0.0, none).expect("the rules");
        let said = again.says();
        assert_eq!(said[1], "1: run 1 awaits ask.name  [house.cotl#1]");
        let said = again.ended(1, Ok(Value::text("Ada")));
        assert_eq!(said, ["keep house.cotl", "2: note Ada"]);
    }
    // The call was not taken yet: it is for the next host to begin.
    let mut w = asks(rules);
    let now = w.made.now();
    let came = crate::world::occurrence("came", "", None);
    w.rules.event(came, now).expect("an event of the place");
    while w.next().expect("a state") != "keep house.cotl" {}
    assert_eq!(w.end(End::WaitingStand), ["run 1 stands"]);
    let mut again = w.starts_again(0.0, none).expect("the rules");
    let said = again.says();
    assert_eq!(said[1], "1: run 1 awaits ask.name  [house.cotl#1]");
    // Where every run is ended, so is the call.
    assert_eq!(
        again.end(End::All),
        ["give up 1", "keep house.cotl", "2: note out (deferred)"]
    );
    assert_eq!(again.ended(2, Ok(Value::None)), ["run 1 stopped"]);
    let mut third = again.starts_again(0.0, none).expect("the rules");
    assert_eq!(third.says(), [""; 0]);
}

/// A host may end before it has taken the first thing from the rules.
#[test]
fn a_host_that_ends_at_once_is_told_of_the_calls_of_the_runs_that_stand() {
    let mut w = asks("on came { defer { note \"out\" }; ask.name }");
    w.event("came", "");
    let ends = |how: End| {
        let mut again = w.starts_again(0.0, none).expect("the rules");
        (again.end(how), again)
    };
    let (goes_on, awaits) = (
        "run 1 of rule 0 goes on",
        "1: run 1 awaits ask.name  [house.cotl#1]",
    );
    for how in [End::AsTheyWait, End::WaitingStand] {
        assert_eq!(ends(how).0, [goes_on, awaits, "run 1 stands"], "{how:?}");
    }
    assert_eq!(
        ends(End::All).0,
        [goes_on, "keep house.cotl", "2: note out (deferred)"]
    );
    let (said, again) = ends(End::AtOnce);
    assert_eq!(said, [goes_on, "run 1 stopped", "keep house.cotl"]);
    assert!(again.rules.is_over());
}

#[test]
fn a_run_whose_call_outlasts_no_host_by_now_is_let_go() {
    let mut w = asks("on came { defer { note \"out\" }; ask.name }");
    w.event("came", "");
    let mut again = w.starts_again(0.0, none).expect("the rules");
    again.nothing_outlasts();
    assert_eq!(
        again.says(),
        [
            "let go house.cotl:Some(1): the host says by now that this call of `ask.name` does not outlast it",
            "keep house.cotl",
        ]
    );
    // The rule has no run by then, and the state has none.
    assert_eq!(
        again.event("came", ""),
        ["run 2 of rule 0 begins", "1: ask.name "].map(|line| line.replace("1: ", "2: "))
    );
    let mut third = w.starts_again(0.0, |made| made.states = again.made.states.clone());
    assert_eq!(third.as_mut().expect("the rules").says(), [""; 0]);
}

/// The next host is told of a run that is gone by what it is not told: the ticket.
#[test]
fn a_run_of_a_text_that_has_changed_is_let_go_and_its_ticket_is_not_said() {
    let mut w = asks(NAMED);
    w.event("came", "");
    let change = |made: &mut Made| made.files[0].1.push('\n');
    let mut again = w.starts_again(0.0, change).expect("the rules");
    let said = again.says();
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(
        said[0].starts_with("let go house.cotl:Some(1): "),
        "{said:?}"
    );
    // What was not kept as this crate keeps it is let go as well.
    let break_it = |from: &'static str, to: &'static str| {
        let of = |made: &mut Made| {
            let bytes = made.states["house.cotl"].clone().expect("a state");
            let at = bytes
                .windows(from.len())
                .position(|of| of == from.as_bytes());
            let at = at.expect("it is there");
            let bytes = [&bytes[..at], to.as_bytes(), &bytes[at + from.len()..]].concat();
            made.states.insert("house.cotl".into(), Ok(bytes));
        };
        w.starts_again(0.0, of).expect("the rules").says()
    };
    let said = break_it("ticket", "tocket");
    assert_eq!(
        said[0],
        "let go house.cotl:Some(1): it is not written as a run is"
    );
}

#[test]
fn an_event_that_restarts_the_rule_gives_the_call_up() {
    let mut w = asks("on came mode restart { ask.name }");
    w.event("came", "");
    assert_eq!(
        w.event("came", ""),
        [
            "give up 1",
            "run 1 stopped",
            "run 2 of rule 0 begins",
            "keep house.cotl",
            "2: ask.name  [house.cotl#2]",
        ]
    );
}

#[test]
fn what_the_next_host_cannot_tell_is_lost_and_is_not_tried_again() {
    let mut w = asks("on came { ask.name retry 3 wait 1s else { note failed.code } }");
    w.event("came", "");
    let mut again = w.starts_again(0.0, none).expect("the rules");
    again.says();
    let mut lost = Failure::new(FailureCode::named("lost"), "nobody knows");
    lost.is_final = true;
    assert_eq!(
        again.ended(1, Err(lost)),
        ["keep house.cotl", "2: note lost"]
    );
}

#[test]
fn the_count_of_the_tickets_is_there_as_long_as_the_state() {
    // A state without a ticket is in the form that an earlier version reads.
    let form = |w: &World| {
        let state = w.made.states["house.cotl"].clone().expect("a state");
        let end = state
            .iter()
            .position(|byte| *byte == b'\n')
            .expect("a line");
        String::from_utf8(state[..end].to_vec()).expect("a text")
    };
    let mut w = asks("keep n = 0\non went { set n = 7 }\non came { ask.name }");
    w.event("went", "");
    assert_eq!(form(&w), "cotl state 0 1");
    w.event("came", "");
    assert_eq!(form(&w), "cotl state 1 1");
    // It stays where the runs are in the form of another version, and are let go.
    let change = |made: &mut Made| {
        let state = made.states["house.cotl"].clone().expect("a state");
        let state = [b"cotl state 1 9".as_slice(), &state[14..]].concat();
        made.states.insert("house.cotl".into(), Ok(state));
    };
    let mut again = w.starts_again(60.0, change).expect("the rules");
    let said = again.says();
    assert!(said[0].starts_with("let go house.cotl:None: "), "{said:?}");
    let said = again.event("came", "");
    assert_eq!(said[2], "2: ask.name  [house.cotl#2]".replace("2: ", "1: "));
    // A state that was taken away begins with another time.
    let mut anew = w
        .starts_again(60.0, |made| made.states.clear())
        .expect("the rules");
    let said = anew.event("came", "");
    assert!(said[2].ends_with(":1777622460000000:1]"), "{said:?}");
}

/// What outlasts every host: the calls that were noted, each with its answer once that
/// came, and what they did. A step of it is one writing to a disk.
#[derive(Clone, Debug, Default)]
struct Outside {
    noted: BTreeMap<String, Option<String>>,
    done: Vec<String>,
}

/// A call that a host has begun to see to: its number, its ticket and what it does.
struct Called {
    number: u64,
    ticket: Option<String>,
    does: String,
}

/// A line of the world of these tests that says a call: `1: note a`, `2: ask.name a
/// [house.cotl#1]`, or `1: run 1 awaits ask.name a [house.cotl#1]`.
fn called(line: &str) -> Option<Called> {
    let (number, call) = line.split_once(": ")?;
    let number = number.parse().ok()?;
    let does = call.split_once(" awaits ").map_or(call, |(_, does)| does);
    let (does, ticket) = match does.split_once(" [") {
        Some((does, ticket)) => (does, Some(ticket.trim_end_matches(']').to_owned())),
        None => (does, None),
    };
    Some(Called {
        number,
        ticket,
        does: does.to_owned(),
    })
}

/// A host lives for so many steps, or until its rules wait for nothing. Gives whether it
/// was killed. Each step is one thing that a disk holds afterwards or does not: a state,
/// a note that a call begins, or what the call did with its answer.
fn lives(w: &mut World, out: &mut Outside, steps: &mut usize) -> bool {
    let mut call: Option<Called> = None;
    let (mut is_new, mut said) = (true, Vec::new());
    loop {
        if *steps == 0 {
            return true;
        }
        *steps -= 1;
        if let Some(of) = &call {
            let answer = match &of.ticket {
                None => {
                    out.done.push(of.does.clone());
                    "none".to_owned()
                }
                Some(ticket) => match out.noted.get(ticket).cloned() {
                    None => {
                        out.noted.insert(ticket.clone(), None);
                        continue;
                    }
                    Some(None) => {
                        out.done.push(of.does.clone());
                        let answer = format!("a{}", out.done.len());
                        out.noted.insert(ticket.clone(), Some(answer));
                        continue;
                    }
                    Some(Some(answer)) => answer,
                },
            };
            // Every third answer is a failure, which the text tries again after.
            let how = match out.done.len() % 3 {
                0 => Err(Failure::new(FailureCode::Failed, "not now")),
                _ => Ok(Value::text(answer)),
            };
            let now = w.made.now();
            w.rules.call_ended(of.number, how, now);
            call = None;
            continue;
        }
        if let Some(line) = w.next() {
            call = called(&line);
            said.extend(call.as_ref().and_then(|call| call.ticket.clone()));
            continue;
        }
        // A call that goes on is awaited by a run, which the host is told of by now.
        if std::mem::take(&mut is_new) {
            let mut open = out.noted.iter().filter(|(_, answer)| answer.is_none());
            assert!(open.all(|(ticket, _)| said.contains(ticket)), "{out:?}");
        }
        let Some(at) = w.rules.wake_at() else {
            return false;
        };
        let passes = Duration(at.0 - w.made.passed);
        w.later(passes.0 as f64 / 1e6);
        let now = w.made.now();
        w.rules.time_passed(now);
    }
}

/// Hosts are killed after so many steps each, and a last one lives to the end. Gives
/// what was done, the kept value `n`, and how many steps the last one had.
fn killed_after(rules: &str, kills: &[usize]) -> (Vec<String>, String, usize) {
    let (mut w, mut out) = (asks(rules), Outside::default());
    let came = crate::world::occurrence("came", "", None);
    let now = w.made.now();
    w.rules.event(came, now).expect("an event of the place");
    for kill in kills {
        let mut steps = *kill;
        if !lives(&mut w, &mut out, &mut steps) {
            break;
        }
        w = w.starts_again(0.5, none).expect("the rules");
    }
    let mut steps = usize::MAX;
    assert!(!lives(&mut w, &mut out, &mut steps));
    let said = w.event("went", "");
    let n = said.last().expect("a line").replace("note n ", "");
    let n = n.split_once(": ").expect("a number").1.to_owned();
    (out.done, n, usize::MAX - steps)
}

const LONG: &str = r#"keep n = 0
action asks(what) {
  ask.name what=what retry 2 wait 3s as who else { set n = n + 10 }
  set n = n + 1
  return who
}
on came {
  ask.name what="first" else { }
  asks "second"
  for x in ["a", "b"] {
    ask.name what=x retry 1 as one
    if x == "a" { wait 5s }
  }
  asks x each x in ["c", "d"] as rest
  set n = n + len(rest)
}
on went { note f"n {n}" }
"#;

/// Whenever a host is killed, each call is done once and the run comes to its end.
#[test]
fn a_host_that_is_killed_between_any_two_steps_loses_and_doubles_no_call() {
    let (done, n, all) = killed_after(LONG, &[]);
    assert!(done.len() == 8 && all > 40, "{done:?}, {all} steps");
    // The event itself is not kept, so a host killed before the first state has lost it.
    let begun = |kills: &[usize]| {
        let is = killed_after(LONG, kills);
        assert!(
            is.0.is_empty() || (is.0 == done && is.1 == n),
            "killed after {kills:?}: {is:?}, and not {done:?}, {n}"
        );
        usize::from(is.0.is_empty())
    };
    let lost: usize = (0..all).map(|first| begun(&[first])).sum();
    assert_eq!(lost, 2);
    // The first steps of the next host are those that take the run up. A third of the
    // pairs, spread over all of them.
    for second in 0..12 {
        for first in (second % 3..all).step_by(3) {
            begun(&[first, second]);
        }
    }
}

/// A call without a ticket ends with its host, and is done twice by none.
#[test]
fn a_call_without_a_ticket_is_not_done_a_second_time() {
    let rules = "keep n = 0\non came {\n  ask.name what=\"a\"\n  note \"b\"\n  ask.name what=\"c\" retry 1\n  note \"d\"\n  wait 1s\n  note \"e\"\n}\non went { note f\"n {n}\" }";
    let (done, _, all) = killed_after(rules, &[]);
    let mut lengths: Vec<usize> = Vec::new();
    for kill in 0..all {
        let (is, ..) = killed_after(rules, &[kill]);
        assert!(
            done.starts_with(&is),
            "killed after {kill}: {is:?}, and not {done:?}"
        );
        lengths.push(is.len());
    }
    // It is lost where the host is killed while it does `note`, and nowhere else.
    lengths.sort_unstable();
    lengths.dedup();
    assert_eq!(lengths, [0, 1, 2, 4, 5, 6], "{done:?}");
}

/// What stands in a state after its first line: the tickets, the kept values and the
/// runs. A state that says no tickets has none.
fn parts(state: &[u8]) -> Vec<Value> {
    let line = state
        .iter()
        .position(|byte| *byte == b'\n')
        .expect("a line");
    let mut rest = &state[line + 1..];
    let parts = std::iter::from_fn(|| Sent::read(&mut rest).map(Sent::into_value));
    let parts: Vec<Value> = parts.collect();
    assert!(rest.is_empty());
    parts
}

fn state_of(forms: &str, parts: &[Value]) -> Vec<u8> {
    let mut state = format!("cotl state {forms}\n").into_bytes();
    for part in parts {
        Sent::of(part).write(&mut state);
    }
    state
}

fn tickets(since: i64, given: i64) -> Value {
    let mut record = Record::default();
    record.set("since".into(), Value::Int(since));
    record.set("given".into(), Value::Int(given));
    Value::Record(record)
}

/// The same run with another value under a name, or without the name.
fn with(run: &Value, name: &str, value: Option<Value>) -> Value {
    let Value::Record(run) = run else {
        panic!("a run is a record");
    };
    let mut other = Record::default();
    for (key, was) in run.iter().filter(|(key, _)| key.as_str() != name) {
        other.set(key.clone(), was.clone());
    }
    if let Some(value) = value {
        other.set(name.into(), value);
    }
    Value::Record(other)
}

fn runs(of: &Value) -> Vec<Value> {
    let Value::List(runs) = of else {
        panic!("the runs are a list");
    };
    runs.iter().cloned().collect()
}

/// The next host, with another state of the file.
fn with_state(w: &World, state: Vec<u8>) -> Result<World, NotRead> {
    w.starts_again(0.0, |made| {
        made.states.insert("house.cotl".to_owned(), Ok(state));
    })
}

#[test]
fn the_last_ticket_is_kept_and_the_one_after_it_is_a_limit() {
    let mut w = asks("on came { ask.name }\non went { ask.name }");
    w.event("came", "");
    let kept = parts(w.made.states["house.cotl"].as_ref().expect("a state"));
    let state = [
        tickets(0, i64::MAX - 1),
        kept[1].clone(),
        Value::list(Vec::new()),
    ];
    let mut w = with_state(&w, state_of("1 1", &state)).expect("the rules");
    let last = format!("[house.cotl:0:{}]", i64::MAX);
    let said = w.event("came", "");
    assert_eq!(
        said[1..],
        ["keep house.cotl", &format!("1: ask.name  {last}")]
    );
    // There is no name for one more call, and what was written is read all the same.
    let no_more =
        "run 2 failed: limit: the state of the file has given every name of a call that there is";
    let said = w.event("went", "");
    assert_eq!(said[1..], [no_more]);
    let mut again = w.starts_again(0.0, none).expect("the state is read");
    let awaits = format!("1: run 1 awaits ask.name  {last}");
    assert_eq!(again.says(), ["run 1 of rule 0 goes on", &awaits]);
    let said = again.event("went", "");
    assert_eq!(said[1..], [no_more]);
}

#[test]
fn a_run_whose_ticket_its_state_did_not_give_is_let_go() {
    let mut w = asks("on came mode parallel 4 { ask.name }");
    w.event("came", "");
    w.event("came", "");
    let whole = parts(w.made.states["house.cotl"].as_ref().expect("a state"));
    let (first, second) = match &runs(&whole[2])[..] {
        [first, second] => (first.clone(), second.clone()),
        other => panic!("{other:?}"),
    };
    let ticket = |run: &Value, ticket: &str| with(run, "ticket", Some(Value::text(ticket)));
    let Value::Record(given) = &whole[0] else {
        panic!("the tickets are a record");
    };
    let Some(Value::Int(since)) = given.get_str("since").cloned() else {
        panic!("a state says since when");
    };
    // As it was written, both go on.
    let mut again = with_state(&w, state_of("1 1", &whole)).expect("the rules");
    let awaits = |said: &[String]| said.iter().filter(|line| line.contains("awaits")).count();
    assert_eq!(awaits(&again.says()), 2);
    // One that goes on beside each of those that do not.
    let let_go = |runs: Vec<Value>, given: i64| {
        let state = [tickets(since, given), whole[1].clone(), Value::list(runs)];
        let mut again = with_state(&w, state_of("1 1", &state)).expect("the rules");
        let said = again.says();
        assert_eq!(awaits(&said), 1, "{said:?}");
        let of = said.iter().filter(|line| line.starts_with("let go "));
        let of: Vec<&String> = of.collect();
        assert_eq!(of.len(), 1, "{said:?}");
        // The next state is without it.
        assert!(said.contains(&"keep house.cotl".to_owned()), "{said:?}");
        let state = again.made.states["house.cotl"].as_ref().expect("a state");
        assert_eq!(runs_of(state), 1);
        of[0].clone()
    };
    fn runs_of(state: &[u8]) -> usize {
        runs(&parts(state)[2]).len()
    }
    let none_of_its = "let go house.cotl:Some(1): its state gave no such ticket";
    for other in [
        format!("house.cotl:{since}:3"),
        format!("house.cotl:{since}:0"),
        format!("house.cotl:{since}:-1"),
        format!("house.cotl:{since}:02"),
        format!("house.cotl:{since}:+2"),
        format!("house.cotl:{since}: 2"),
        format!("house.cotl:{since}:"),
        format!("house.cotl:{since}:99999999999999999999"),
        format!("house.cotl:0{since}:2"),
        format!("house.cotl:{}:2", since + 1),
        format!("shed.cotl:{since}:2"),
        "2".to_owned(),
        String::new(),
    ] {
        let runs = vec![first.clone(), ticket(&second, &other)];
        assert_eq!(let_go(runs, 2), none_of_its, "{other:?}");
    }
    // A state that is older than the run says a smaller count.
    assert_eq!(let_go(vec![first.clone(), second.clone()], 1), none_of_its);
    // Two runs with one ticket: the first of them has it.
    let twice = ticket(&second, &format!("house.cotl:{since}:1"));
    assert_eq!(
        let_go(vec![first.clone(), twice], 2),
        "let go house.cotl:Some(1): another run of its state has the same ticket"
    );
    // A run that waits for a time has no ticket, and one that waits for a call no time.
    let both = with(&second, "at", Some(Value::Int(5)));
    let neither = with(&second, "ticket", None);
    let number = with(&second, "ticket", Some(Value::Int(2)));
    for run in [both, neither, number] {
        assert_eq!(
            let_go(vec![first.clone(), run], 2),
            "let go house.cotl:Some(1): it is not written as a run is"
        );
    }
    // A state that never gave a ticket.
    let state = [whole[1].clone(), Value::list(vec![first.clone()])];
    let mut again = with_state(&w, state_of("0 1", &state)).expect("the rules");
    assert_eq!(again.says(), [none_of_its, "keep house.cotl"]);
}

#[test]
fn a_state_whose_tickets_are_none_is_refused() {
    let mut w = asks("on came { ask.name }");
    w.event("came", "");
    let whole = parts(w.made.states["house.cotl"].as_ref().expect("a state"));
    let without = |name: &str| with(&whole[0], name, None);
    for other in [
        Value::None,
        Value::Int(1),
        Value::list(Vec::new()),
        without("since"),
        without("given"),
        with(&whole[0], "given", Some(Value::text("1"))),
        tickets(0, 0),
        tickets(0, -1),
        tickets(0, i64::MIN),
    ] {
        let state = [other.clone(), whole[1].clone(), whole[2].clone()];
        match with_state(&w, state_of("1 1", &state)) {
            Err(NotRead::State { file, why, .. }) => {
                assert_eq!((file.as_str(), why), ("house.cotl", Unread::NoState));
            }
            other_end => panic!("{other:?}: {:?}", other_end.map(|_| "it was read")),
        }
    }
}

/// An answer that was handed over and that the rules had not taken yet when the host
/// ended: the run stands at its call, so the next host is told of it and needs the
/// answer once more.
#[test]
fn an_answer_that_was_not_taken_is_asked_of_the_next_host() {
    let mut w = asks(NAMED);
    w.event("came", "");
    let now = w.made.now();
    w.rules.call_ended(1, Ok(Value::text("Ada")), now);
    assert_eq!(w.end(End::WaitingStand), ["run 1 stands"]);
    let mut again = w.starts_again(0.0, none).expect("the rules");
    let said = again.says();
    assert_eq!(said[1], "1: run 1 awaits ask.name  [house.cotl#1]");
    let said = again.ended(1, Ok(Value::text("Ada")));
    assert_eq!(said, ["keep house.cotl", "2: note Ada"]);
}

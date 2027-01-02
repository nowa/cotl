//! What a program is told that sets rules off with this crate (RFC 0019, "The rules in
//! a program of one's own"), on a clock that a test moves.

mod apart;
mod gathered;
mod judged;
mod outlasts;
mod started;
mod why_not;
mod world;

use cotl_core::{Act, Duration, Failure, FailureCode, Time, Value};
use std::sync::atomic::{AtomicBool, Ordering};

use cotl_rules::{Asker, End, NotRead, Now, Output, RuleFacts, Rules, Unread};
use world::{Made, World, occurrence, world};

fn failed(message: &str) -> Box<Failure> {
    Failure::new(FailureCode::Refused, message)
}

/// A `for` goes through a stream at a place of level 3 alone.
fn at_level_3(rules: &str) -> World {
    let mut made = Made::of(rules);
    made.place = r#"{"place": "test", "level": 3, "packs": ["t", "clock"], "keeps": true}"#.into();
    made.starts().unwrap_or_else(|why| panic!("{why}"))
}

/// The pack of this crate has the events of the clock as the standard pack says them, and
/// no fact, since a host of rules alone gives none.
#[test]
fn the_pack_of_the_clock_has_its_events_alone() {
    let told = |pack: cotl_core::Pack| {
        let place = r#"{"place": "p", "level": 2, "packs": ["clock"], "units": 1000, "calls": 10}"#;
        let place = cotl_core::Place::from_json(place).expect("the place");
        let host = cotl_core::Host::new(place, vec![pack]).expect("the host");
        let mut lines = host.described_json();
        // The first says the place.
        lines.remove(0);
        lines
    };
    let own = told(cotl_rules::clock());
    let mut standard = told(cotl_std::clock());
    assert!(standard[0].contains("clock.now"), "{}", standard[0]);
    standard.remove(0);
    assert_eq!(own, standard);
    assert_eq!(own.len(), 2);

    // A rule that reads the time now is refused where nobody gives it.
    let refused = Made::of("on clock.tick 1m when clock.now.hour == 9 => none").starts();
    let Err(NotRead::Files(files)) = refused else {
        panic!("a rule that reads a fact which nobody gives is taken");
    };
    let findings = &files[0].1;
    assert!(findings[0].message.contains("clock.now"), "{findings:?}");
}

#[test]
fn a_rule_is_set_off_by_its_event_and_its_calls_go_through_the_host() {
    let mut w = world("on came when event.n > 1 {\n  ask.name as who\n  note who\n}");
    assert_eq!(w.event("came", "{n: 1}"), [""; 0]);
    assert_eq!(w.event("went", "{n: 2}"), [""; 0]);
    assert_eq!(
        w.event("came", "{n: 2}"),
        ["run 1 of rule 0 begins", "1: ask.name "]
    );
    // A number that nobody waits for is passed over, and so is one of another kind.
    assert_eq!(w.ended(9, Ok(Value::None)), [""; 0]);
    assert_eq!(w.element(1, Some("x")), [""; 0]);
    assert_eq!(w.ended(1, Ok(Value::text("Ada"))), ["2: note Ada"]);
    assert_eq!(w.ended(1, Ok(Value::text("Bob"))), [""; 0]);
    assert_eq!(
        w.ended(2, Err(failed("no ink"))),
        ["run 1 failed: refused: no ink"]
    );
    assert_eq!(w.rules.wake_at(), None);
    let now = Now {
        passed: Duration(0),
        wall: Time::FIRST,
    };
    let unknown = w.rules.event(occurrence("no.event", "", None), now);
    assert_eq!(
        unknown.unwrap_err().to_string(),
        "the place has no event `no.event`"
    );
}

struct NoFacts;

impl RuleFacts for NoFacts {
    fn fact(&mut self, _: Asker, _: &str, _: &[Value]) -> cotl_core::Fallible<Value> {
        Ok(Value::None)
    }
}

#[test]
fn a_condition_that_fails_does_not_hold_and_is_told() {
    let mut w = world("on came when event.n > 1 { note \"a\" }\non came { note \"b\" }");
    assert_eq!(
        w.event("came", ""),
        [
            "condition of rule 0 failed: the record has no field `n`",
            "run 1 of rule 1 begins",
            "1: note b",
        ]
    );
}

#[test]
fn an_event_is_for_the_rules_that_the_host_says() {
    let mut w = world("on came { note \"a\" }\non came { note \"b\" }\non went { note \"c\" }");
    // Each once, in the order of the text, and none that does not name the event.
    let said = w.event_for("came", "", Some(vec![1, 2, 9, 1]));
    assert_eq!(said, ["run 1 of rule 1 begins", "1: note b"]);
    assert_eq!(w.event_for("came", "", Some(vec![])), [""; 0]);
    // The order and the count of the host say nothing.
    let mut w = world("on came mode parallel 3 { note \"a\" }\non came { note \"b\" }");
    w.gives("note", Ok(Value::None));
    let said = w.event_for("came", "", Some(vec![1, 0, 0]));
    let notes: Vec<&String> = said.iter().filter(|line| line.contains("note")).collect();
    assert_eq!(notes, ["1: note a", "2: note b"], "{said:?}");
}

#[test]
fn an_event_that_a_rule_names_twice_sets_it_off_once() {
    let mut w = world("on came, went, came mode parallel 3 { note \"a\" }");
    let once = |run: u32| {
        [
            format!("run {run} of rule 0 begins"),
            format!("{run}: note a"),
        ]
    };
    assert_eq!(w.event("came", ""), once(1));
    assert_eq!(w.event("went", ""), once(2));
}

/// However many rules name an event, and however many name one before or behind it.
#[test]
fn each_rule_that_names_an_event_is_set_off_by_it() {
    for (before, named, behind) in (0..100).map(|n| (n / 25, n / 5 % 5, n % 5)) {
        // Those of the event stand apart in the file, and are set off in its order.
        let mut rules = vec!["on went { note \"b\" }"; behind];
        rules.extend(vec!["on came { note \"a\" }"; before]);
        for at in 0..named {
            rules.insert(at * 2 % (rules.len() + 1), "on left { note \"n\" }");
        }
        let wanted: Vec<_> = (0..rules.len())
            .filter(|&rule| rules[rule].starts_with("on left"))
            .zip(1..)
            .flat_map(|(rule, run)| {
                [
                    format!("run {run} of rule {rule} begins"),
                    format!("{run}: note n"),
                ]
            })
            .collect();
        let said = world(&rules.join("\n")).event("left", "");
        assert_eq!(said, wanted, "{before} {named} {behind}");
    }
}

#[test]
fn the_mode_of_a_rule_says_what_becomes_of_an_event_while_it_runs() {
    let steps = "{ note f\"in {event.n}\" }";
    let mut single = world(&format!("on came mode single {steps}"));
    single.event("came", "{n: 1}");
    assert_eq!(single.event("came", "{n: 2}"), [""; 0]);
    assert_eq!(single.ended(1, Ok(Value::None)), ["run 1 done"]);

    let mut queue = world(&format!("on came mode queue 1 {steps}"));
    queue.event("came", "{n: 1}");
    assert_eq!(queue.event("came", "{n: 2}"), [""; 0]);
    assert_eq!(queue.event("came", "{n: 3}"), [""; 0]);
    let next = ["run 1 done", "run 2 of rule 0 begins", "2: note in 2"];
    assert_eq!(queue.ended(1, Ok(Value::None)), next);
    assert_eq!(queue.ended(2, Ok(Value::None)), ["run 2 done"]);

    let mut parallel = world(&format!("on came mode parallel 2 {steps}"));
    parallel.event("came", "{n: 1}");
    let second = ["run 2 of rule 0 begins", "2: note in 2"];
    assert_eq!(parallel.event("came", "{n: 2}"), second);
    assert_eq!(parallel.event("came", "{n: 3}"), [""; 0]);
    assert_eq!(parallel.ended(2, Ok(Value::None)), ["run 2 done"]);
    assert_eq!(parallel.ended(1, Ok(Value::None)), ["run 1 done"]);
}

#[test]
fn restart_ends_the_run_with_its_deferred_steps_before_the_next_begins() {
    let mut w = world(
        "on came mode restart {\n  defer { note f\"out {event.n}\" }\n  note f\"in {event.n}\"\n}",
    );
    w.event("came", "{n: 1}");
    assert_eq!(
        w.event("came", "{n: 2}"),
        ["give up 1", "2: note out 1 (deferred)"]
    );
    // The event that comes meanwhile takes the place of the one that waits.
    assert_eq!(w.event("came", "{n: 3}"), [""; 0]);
    // What was given up is passed over.
    assert_eq!(w.ended(1, Ok(Value::None)), [""; 0]);
    let next = ["run 1 stopped", "run 2 of rule 0 begins", "3: note in 3"];
    assert_eq!(w.ended(2, Ok(Value::None)), next);
}

/// The host tells the end of the last deferred step and a later event before it asks what is
/// to be done.
#[test]
fn restart_begins_no_run_for_an_older_event_behind_a_newer_one() {
    let mut w = world(
        "on came mode restart {\n  defer { note f\"out {event.n}\" }\n  note f\"in {event.n}\"\n}",
    );
    w.event("came", "{n: 1}");
    let first = w.event("came", "{n: 2}");
    assert_eq!(first, ["give up 1", "2: note out 1 (deferred)"]);
    let now = w.made.now();
    w.rules.call_ended(2, Ok(Value::None), now);
    let last = world::occurrence("came", "{n: 3}", None);
    w.rules.event(last, now).expect("the event");
    let next = ["run 1 stopped", "run 2 of rule 0 begins", "3: note in 3"];
    assert_eq!(w.says(), next);
    assert_eq!(w.ended(3, Ok(Value::None)), ["4: note out 3 (deferred)"]);
    assert_eq!(w.ended(4, Ok(Value::None)), ["run 2 done"]);
}

#[test]
fn waits_end_at_their_time_and_the_host_is_told_when_to_come_back() {
    let mut w = world("on came {\n  wait 2s\n  note \"a\"\n  wait 0s\n  note \"b\"\n}");
    w.gives("note", Ok(Value::None));
    w.later(10.0);
    assert_eq!(
        w.event("came", ""),
        ["run 1 of rule 0 begins", "keep house.cotl"]
    );
    assert_eq!(w.rules.wake_at().expect("a time").0, 12_000_000);
    assert_eq!(w.after(1.9), [""; 0]);
    // The state is without the run before the call that follows the wait.
    let rest = ["keep house.cotl", "1: note a", "2: note b", "run 1 done"];
    assert_eq!(w.after(0.1), rest);
    assert_eq!(w.rules.wake_at(), None);
}

#[test]
fn wait_until_looks_when_facts_have_changed_and_ends_at_its_limit() {
    let rules = "on came {\n  wait until door up to 10s else { note \"late\"; return none }\n  note \"open\"\n}";
    let mut w = world(rules);
    w.is("door", Value::bool(false));
    assert_eq!(
        w.event("came", ""),
        ["run 1 of rule 0 begins", "keep house.cotl"]
    );
    assert_eq!(w.rules.wake_at().expect("its limit").0, 10_000_000);
    // A look that finds nothing changes nothing that is kept, nor the limit.
    w.later(4.0);
    assert_eq!(w.facts_changed(), [""; 0]);
    assert_eq!(w.rules.wake_at().expect("its limit").0, 10_000_000);
    w.is("door", Value::bool(true));
    // Told only that the time went on, it does not look.
    assert_eq!(w.told(), [""; 0]);
    assert_eq!(w.facts_changed(), ["keep house.cotl", "1: note open"]);

    let mut late = world(rules);
    late.is("door", Value::bool(false));
    late.event("came", "");
    assert_eq!(late.after(10.0), ["keep house.cotl", "1: note late"]);
}

#[test]
fn a_host_that_cannot_tell_of_facts_has_them_looked_at_every_so_often() {
    let mut made = Made::of("on came {\n  wait until door up to 10s\n  note \"open\"\n}");
    made.look_every = Some(3);
    let mut w = made.starts().expect("the rules");
    w.is("door", Value::bool(false));
    w.event("came", "");
    assert_eq!(w.rules.wake_at().expect("a look").0, 3_000_000);
    assert_eq!(w.after(5.0), [""; 0]);
    w.is("door", Value::bool(true));
    assert_eq!(w.rules.wake_at().expect("a look").0, 6_000_000);
    assert_eq!(w.after(1.0), ["keep house.cotl", "1: note open"]);
    // The last look is at the limit.
    w.is("door", Value::bool(false));
    w.ended(1, Ok(Value::None));
    w.event("came", "");
    w.after(9.0);
    assert_eq!(w.rules.wake_at().expect("the limit").0, 16_000_000);
}

#[test]
fn all_that_wait_for_a_value_look_at_one_moment() {
    let mut made = Made::of("on came mode parallel 9 {\n  wait until door up to 1h\n}");
    made.look_every = Some(3);
    let mut w = made.starts().expect("the rules");
    w.is("door", Value::bool(false));
    let looks = |w: &mut World, at: i64| {
        assert_eq!(w.rules.wake_at().expect("a look").0, at * 1_000_000);
    };
    w.event("came", "");
    looks(&mut w, 3);
    // One that begins later looks with the first, and not three seconds after it began.
    w.later(1.0).event("came", "");
    looks(&mut w, 3);
    w.after(2.0);
    looks(&mut w, 6);
    // A word of the host is a look of all as well.
    w.later(1.0).facts_changed();
    looks(&mut w, 7);
    w.is("door", Value::bool(true));
    let said = w.after(3.0);
    assert!(
        said.contains(&"run 1 done".to_owned()) && said.contains(&"run 2 done".to_owned()),
        "{said:?}"
    );
    // Nothing waits by then. A wait that begins looks after the whole time.
    w.is("door", Value::bool(false));
    w.later(10.0).event("came", "");
    looks(&mut w, 20);
}

#[test]
fn held_and_every_go_by_their_condition() {
    let rules = "on came held 5s every 10s when door {\n  note \"on\"\n}";
    let mut w = world(rules);
    w.gives("note", Ok(Value::None));
    w.is("door", Value::bool(true));
    assert_eq!(
        w.event("came", ""),
        ["run 1 of rule 0 begins", "keep house.cotl"]
    );
    assert_eq!(
        w.after(5.0),
        ["keep house.cotl", "1: note on", "keep house.cotl"]
    );
    // The machine sleeps for an hour: the steps come once, and 10 s after that again.
    w.later(3600.0);
    assert_eq!(
        w.told(),
        ["keep house.cotl", "2: note on", "keep house.cotl"]
    );
    assert_eq!(w.after(9.0), [""; 0]);
    w.is("door", Value::bool(false));
    assert_eq!(w.after(1.0), ["run 1 done", "keep house.cotl"]);

    // A condition that ends before its time: nothing is done.
    let mut short = world(rules);
    short.is("door", Value::bool(true));
    short.event("came", "");
    short.later(3.0).is("door", Value::bool(false));
    assert_eq!(short.facts_changed(), ["run 1 done", "keep house.cotl"]);
}

#[test]
fn the_clock_sets_rules_off_once_however_often_its_time_passed() {
    let mut w = world(
        "on clock.tick 10s { note event.time }\non clock.at \"08:01\" { note \"morning\" }\non clock.tick 10s { note \"too\" }",
    );
    w.gives("note", Ok(Value::None));
    assert_eq!(w.rules.wake_at().expect("the tick").0, 10_000_000);
    let first = ["run 1 of rule 0 begins", "run 2 of rule 2 begins"];
    let said = w.after(10.0);
    assert!(
        first.iter().all(|line| said.contains(&(*line).to_owned())),
        "{said:?}"
    );
    assert!(said.contains(&"1: note +10s".to_owned()), "{said:?}");
    // The lid is closed for two days.
    w.later(2.0 * 86_400.0);
    let said = w.told();
    let notes: Vec<&str> = said
        .iter()
        .filter_map(|line| line.split_once(": note ").map(|(_, text)| text))
        .collect();
    assert_eq!(notes, ["+172810s", "too", "morning"]);
    assert_eq!(w.told(), [""; 0]);
    // The next is a whole number of ticks after the first.
    let next = w.rules.wake_at().expect("the tick").0;
    assert_eq!(next, w.made.passed + 10_000_000);
}

/// Each time that a rule names is its own: none is taken for another of the same rule,
/// and a rule that names one of them too is set off by that one alone.
#[test]
fn a_rule_that_names_several_times_is_set_off_at_each() {
    let mut w = world(
        "on clock.at \"08:01\", clock.at \"08:03\", clock.at \"08:01\" { note \"both\" }\non clock.at \"08:03\" { note \"late\" }",
    );
    w.gives("note", Ok(Value::None));
    let notes = |said: Vec<String>| -> Vec<String> {
        said.iter()
            .filter_map(|line| Some(line.split_once(": note ")?.1.to_owned()))
            .collect()
    };
    assert_eq!(notes(w.after(60.0)), ["both"]);
    assert_eq!(notes(w.after(60.0)), [""; 0]);
    assert_eq!(notes(w.after(60.0)), ["both", "late"]);

    let mut w = world(
        "on clock.tick 40s, clock.tick 60s, clock.tick 1m { note \"both\" }\non clock.tick 1m { note \"minute\" }",
    );
    w.gives("note", Ok(Value::None));
    assert_eq!(notes(w.after(40.0)), ["both"]);
    assert_eq!(notes(w.after(20.0)), ["both", "minute"]);
    assert_eq!(notes(w.after(20.0)), ["both"]);
}

#[test]
fn a_time_of_day_goes_by_the_wall_and_by_the_zone_as_it_is() {
    let mut w = world("on clock.at \"09:30\" { note event.time }");
    w.gives("note", Ok(Value::None));
    // It is 08:00 in UTC. The person travels, and their clocks show 09:00.
    assert_eq!(w.rules.wake_at().expect("the time").0, 5_400_000_000);
    w.hours_ahead(1);
    w.later(60.0);
    assert_eq!(w.told(), [""; 0]);
    assert_eq!(w.rules.wake_at().expect("the time").0, 1_800_000_000);
    let said = w.after(1740.0);
    assert!(said.contains(&"1: note +1800s".to_owned()), "{said:?}");
    // The wall is put back by ten minutes: what came does not come again.
    w.made.wall -= 600_000_000;
    let said = w.after(1200.0);
    assert!(said.is_empty(), "{said:?}");
}

#[test]
fn an_answer_is_what_the_pack_makes_of_what_the_rules_gave() {
    let mut w = world(
        "on may => allow()\non may {\n  ask.name as who\n  if who == \"Eve\" { return deny() }\n}\non may { wait 1s; return ask() }",
    );
    // The second rule may still deny, whatever the first says.
    let said = w.event("may", "");
    assert!(
        !said.iter().any(|line| line.starts_with("answer")),
        "{said:?}"
    );
    let said = w.ended(1, Ok(Value::text("Eve")));
    assert_eq!(said, ["run 2 done", "answer 1: deny"]);
    // `ask` stands before `allow`, and is awaited.
    w.after(1.0);
    w.event("may", "");
    assert_eq!(w.ended(2, Ok(Value::text("Bob"))), ["run 5 done"]);
    let said = w.after(1.0);
    assert_eq!(said.last().expect("a line"), "answer 2: ask", "{said:?}");
}

#[test]
fn an_answer_is_said_at_its_time_whatever_the_runs_do() {
    let mut w = world("on may => allow()\non may { ask.name; return deny() }");
    w.event("may", "");
    assert_eq!(w.rules.wake_at().expect("the answer").0, 5_000_000);
    assert_eq!(w.after(5.0), ["answer 1: allow (1 late)"]);
    // The run goes on, and what it answers comes too late.
    assert_eq!(w.ended(1, Ok(Value::text("Eve"))), ["run 2 done"]);
    // An event that no rule answers has an answer as well.
    let mut none = world("on came { note \"a\" }");
    assert_eq!(none.event("may", ""), ["answer 1: nothing"]);
}

#[test]
fn the_first_rule_that_answers_has_the_event() {
    let mut w =
        world("on who { ask.name as who; if who { return it(who) } }\non who => it(\"nobody\")");
    let said = w.event("who", "");
    assert!(
        !said.iter().any(|line| line.starts_with("answer")),
        "{said:?}"
    );
    assert_eq!(
        w.ended(1, Ok(Value::text("Ada"))),
        ["run 1 done", "answer 1: it Ada"]
    );
    w.event("who", "");
    assert_eq!(
        w.ended(2, Ok(Value::text(""))),
        ["run 3 done", "answer 2: it nobody"]
    );
}

#[test]
fn a_stream_is_opened_gone_through_and_let_go() {
    let mut w = at_level_3(
        "on came {\n  for knock in knocks(\"gate\") {\n    if knock == \"enough\" { break }\n    note knock\n  }\n  note \"end\"\n}",
    );
    w.gives("note", Ok(Value::None));
    let opens = [
        "run 1 of rule 0 begins",
        "open 1: knocks gate",
        "2: next of 1",
    ];
    assert_eq!(w.event("came", ""), opens);
    assert_eq!(w.element(2, Some("one")), ["3: note one", "4: next of 1"]);
    assert_eq!(
        w.element(4, Some("enough")),
        ["close 1", "5: note end", "run 1 done"]
    );
    // One that ends by itself is not let go once more.
    w.event("came", "");
    assert_eq!(w.element(7, None), ["8: note end", "run 2 done"]);
    // Neither is one that fails.
    w.event("came", "");
    let now = Now {
        passed: Duration(w.made.passed),
        wall: Time::FIRST,
    };
    w.rules.next_element(10, Err(failed("no line")), now);
    assert_eq!(w.says(), ["run 3 failed: refused: no line"]);
}

#[test]
fn a_stream_of_a_run_that_is_ended_is_let_go() {
    let mut w =
        at_level_3("on came mode restart {\n  for knock in knocks(\"gate\") { note knock }\n}");
    w.event("came", "");
    let said = w.event("came", "");
    let next = [
        "give up 2",
        "close 1",
        "run 1 stopped",
        "run 2 of rule 0 begins",
        "open 3: knocks gate",
        "4: next of 3",
    ];
    assert_eq!(said, next);
}

#[test]
fn a_state_stands_before_the_call_and_the_answer_that_build_on_it() {
    let mut w = world(
        "keep n = 0\non may {\n  set n = n + 1\n  note f\"{n}\"\n  set n = n + 1\n  return allow()\n}",
    );
    let said = w.event("may", "");
    assert_eq!(
        said,
        ["run 1 of rule 0 begins", "keep house.cotl", "1: note 1"]
    );
    let said = w.ended(1, Ok(Value::None));
    assert_eq!(said, ["run 1 done", "keep house.cotl", "answer 1: allow"]);
    // A value that is set to what it was is not written.
    let mut same = world("keep n = 0\non came { set n = event.n }");
    assert_eq!(same.event("came", "{n: 3}").len(), 3);
    assert_eq!(
        same.event("came", "{n: 3}"),
        ["run 2 of rule 0 begins", "run 2 done"]
    );
}

#[test]
fn a_state_that_could_not_be_kept_comes_again_with_the_next_thing() {
    let mut w = world("keep n = 0\non came { set n = event.n }");
    w.event("came", "{n: 1}");
    assert_eq!(w.not_kept("house.cotl"), [""; 0]);
    assert_eq!(w.told(), ["keep house.cotl"]);
    assert_eq!(w.told(), [""; 0]);
}

#[test]
fn kept_values_and_runs_that_wait_are_there_when_the_host_starts_again() {
    let rules = "keep n = 0\non came {\n  set n = n + 1\n  wait 1h\n  note f\"{event.who} {n}\"\n}\non went { note f\"{n}\" }";
    let mut w = world(rules);
    w.event("came", "{who: \"Ada\"}");
    w.later(600.0);
    // Twenty minutes with no host.
    let mut again = w.starts_again(1200.0, |_| {}).expect("the rules");
    assert_eq!(again.says(), ["run 1 of rule 0 goes on"]);
    assert_eq!(
        again.rules.wake_at().expect("the wait").0,
        77 + 1_800_000_000
    );
    assert_eq!(
        again.event("went", ""),
        ["run 2 of rule 1 begins", "1: note 1"]
    );
    assert_eq!(again.after(1800.0), ["keep house.cotl", "2: note Ada 1"]);
    // One whose time passed with no host goes on at once.
    let mut late = w.starts_again(7200.0, |_| {}).expect("the rules");
    let said = late.says();
    assert_eq!(said, ["run 1 of rule 0 goes on"]);
    assert_eq!(late.after(0.0), ["keep house.cotl", "1: note Ada 1"]);
}

/// A machine without a clock of its own starts with a time that is long over, and has it
/// set once it has asked the network.
#[test]
fn a_wait_that_is_taken_up_ends_at_its_time_when_the_clock_is_set() {
    const DAYS: f64 = 3.0 * 86_400.0;
    let rules = "on came {\n  wait 1h\n  note \"a\"\n  wait 1h\n  note \"b\"\n}";
    let mut w = world(rules);
    w.event("came", "");
    let mut again = w.starts_again(600.0 - DAYS, |_| {}).expect("the rules");
    assert_eq!(again.says(), ["run 1 of rule 0 goes on"]);
    let left = |again: &World| {
        let at = again.rules.wake_at().expect("the wait").0;
        (at - again.made.passed) / Duration::SECOND
    };
    assert_eq!(left(&again), DAYS as i64 + 3000);
    // The clock is set, and the wait has not ended yet: the rules say when it does.
    let set = |w: &mut World, seconds: f64| w.made.wall += (seconds * 1e6) as i64;
    set(&mut again, DAYS);
    assert_eq!(again.told(), [""; 0]);
    assert_eq!(left(&again), 3000);
    // It is set back, and forward past the end.
    set(&mut again, -60.0);
    assert_eq!(again.told(), [""; 0]);
    assert_eq!(left(&again), 3060);
    set(&mut again, DAYS);
    assert_eq!(again.told(), ["keep house.cotl", "1: note a"]);
    // The next wait is one of this host, and goes by what passes.
    assert_eq!(again.ended(1, Ok(Value::None)), ["keep house.cotl"]);
    set(&mut again, DAYS);
    assert_eq!(again.told(), [""; 0]);
    assert_eq!(left(&again), 3600);

    // So does the limit of a `wait until`, also of one that has looked again since.
    let mut w = world("on came { wait until door up to 1h else { note \"shut\" } }");
    w.is("door", Value::bool(false));
    w.event("came", "");
    let mut again = w.starts_again(-DAYS, |_| {}).expect("the rules");
    again.says();
    assert_eq!(again.facts_changed(), [""; 0]);
    set(&mut again, DAYS + 3540.0);
    assert_eq!(again.facts_changed(), [""; 0]);
    assert_eq!(left(&again), 60);
    set(&mut again, 60.0);
    assert_eq!(again.told(), ["keep house.cotl", "1: note shut"]);
}

/// A file has its state by its name.
#[test]
fn two_files_of_one_name_are_refused() {
    let refused = |made: Made| match made.starts() {
        Err(NotRead::SameName(file)) => file,
        other => panic!(
            "the files are refused: {:?}",
            other.map(|_| "they were read")
        ),
    };
    let rules = "keep n = 0\non came { set n = n + 1 }";
    let mut made = Made::of(rules);
    made.files.push(("house.cotl".into(), rules.into()));
    assert_eq!(refused(made.clone()), "house.cotl");
    made.place = made.place.replace(r#""keeps": true"#, r#""keeps": false"#);
    for (_, text) in &mut made.files {
        *text = "on came { note \"a\" }".into();
    }
    assert_eq!(refused(made), "house.cotl");

    // A file that another uses, with a `keep`: the same text is the same file, and another
    // text is another one.
    let uses = "use \"count.cotl\" as count\non went { note f\"{count.shown()}\" }";
    let count = "keep n = 0\nfn shown() = n\non came { set n = n + 1 }";
    let mut made = Made::of(uses);
    made.files.push(("count.cotl".into(), count.into()));
    made.used.insert("count.cotl".into(), count.into());
    let mut w = made.clone().starts().unwrap_or_else(|why| panic!("{why}"));
    w.event("came", "");
    assert_eq!(w.event("went", ""), ["run 2 of rule 0 begins", "1: note 1"]);
    made.used
        .insert("count.cotl".into(), format!("{count} # another"));
    assert_eq!(refused(made), "count.cotl");
}

#[test]
fn a_state_that_the_host_does_not_read_is_not_begun_anew() {
    let w = world("keep n = 0\non came { set n = n + 1 }");
    let of = |made: &mut Made| {
        let why = "the disk does not answer".to_owned();
        made.states.insert("house.cotl".into(), Err(why));
    };
    let Err(why) = w.starts_again(0.0, of) else {
        panic!("the rules start with nothing in its place");
    };
    assert_eq!(
        why.to_string(),
        "the state of house.cotl is not read: the disk does not answer"
    );
}

#[test]
fn a_run_that_waits_for_more_than_a_time_is_not_kept() {
    let mut w = world("on came { note \"a\"; note \"b\" }");
    w.event("came", "");
    w.ended(1, Ok(Value::None));
    assert_eq!(w.kept, 0);
    let mut again = w.starts_again(1.0, |_| {}).expect("the rules");
    assert_eq!(again.says(), [""; 0]);
}

#[test]
fn a_run_whose_texts_have_changed_is_let_go_and_its_values_stay() {
    let rules = "use \"names.cotl\" as names\nkeep n = 0\non came {\n  set n = 7\n  wait 1h\n  note names.hers\n}\non went { note f\"{n}\" }";
    let mut made = Made::of(rules);
    made.used
        .insert("names.cotl".into(), "let hers = \"Ada\"".into());
    let mut w = made.starts().unwrap_or_else(|why| panic!("{why}"));
    w.event("came", "");
    let changed = |made: &mut Made| {
        made.used
            .insert("names.cotl".into(), "let hers = \"Eve\"".into());
    };
    let mut again = w.starts_again(60.0, changed).expect("the rules");
    let said = [
        "let go house.cotl:Some(3): the file names.cotl is no longer the same",
        "keep house.cotl",
    ];
    assert_eq!(again.says(), said);
    assert_eq!(
        again.event("went", ""),
        ["run 1 of rule 1 begins", "1: note 7"]
    );
}

/// A version that has no bytes says of such a state that a later one wrote it, and lets such
/// runs go. A state without bytes is as it was, also where there were some before.
#[test]
fn a_state_with_bytes_is_in_a_form_of_its_own() {
    let mut w = world(
        "keep n = 0\non came { set n = if n == 0 then x\"00 ff\" else 1 }\n\
         on went { let b = x\"01\"; wait 1h; note hex.encode(b) }\n\
         on heard { note hex.encode(n) }",
    );
    let form = |w: &World| {
        let state = w.made.states["house.cotl"].clone().expect("a state");
        String::from_utf8(state[..14].to_vec()).expect("a text")
    };
    w.event("came", "");
    assert_eq!(form(&w), "cotl state 2 1");
    w.event("went", "");
    assert_eq!(form(&w), "cotl state 2 2");
    // Both are there at the next host.
    let mut again = w.starts_again(10.0, |_| {}).expect("the rules");
    assert_eq!(again.says(), ["run 1 of rule 1 goes on"]);
    let said = ["run 2 of rule 2 begins", "1: note 00ff"];
    assert_eq!(again.event("heard", ""), said);
    again.event("came", "");
    assert_eq!(form(&again), "cotl state 0 2");
    assert_eq!(again.after(3600.0), ["keep house.cotl", "2: note 01"]);
    assert_eq!(form(&again), "cotl state 0 1");
}

#[test]
fn the_two_numbers_of_a_state_are_read_apart() {
    let mut w = world("keep n = 0\non came { set n = 7; wait 1h }\non went { note f\"{n}\" }");
    w.event("came", "");
    let state = w.made.states["house.cotl"].clone().expect("a state");
    let line = b"cotl state 0 1\n";
    assert!(state.starts_with(line), "{state:?}");
    let with = |forms: &str| [forms.as_bytes(), &state[line.len()..]].concat();
    // Runs in another form are let go, whatever stands there. The values stay.
    let other = |made: &mut Made| {
        let mut other = with("cotl state 0 0\n");
        other.extend(b"and more");
        made.states.insert("house.cotl".into(), Ok(other));
    };
    let mut again = w.starts_again(0.0, other).expect("the rules");
    let said = again.says();
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(said[0].starts_with("let go house.cotl:None: "), "{said:?}");
    assert_eq!(
        again.event("went", ""),
        ["run 1 of rule 1 begins", "1: note 7"]
    );
    // Values in the form of a later version, and what is no state, are refused.
    for (bytes, expected) in [
        (with("cotl state 4 1\n"), Unread::Later(4)),
        (with("cotl state x 1\n"), Unread::NoState),
        (with("cotl folder 0 0\n"), Unread::NoState),
        (state[..state.len() - 1].to_vec(), Unread::NoState),
        ([&state[..], b"more"].concat(), Unread::NoState),
        (Vec::new(), Unread::NoState),
    ] {
        let of = |made: &mut Made| {
            made.states.insert("house.cotl".into(), Ok(bytes));
        };
        match w.starts_again(0.0, of) {
            Err(NotRead::State { file, why, .. }) => {
                assert_eq!((file.as_str(), why), ("house.cotl", expected));
            }
            other => panic!("the state is refused: {:?}", other.map(|_| "it was read")),
        }
    }
}

#[test]
fn the_host_ends_and_lets_what_waits_stand_or_ends_it_too() {
    let rules = "on came {\n  defer { note \"out\" }\n  wait 1h\n}\non went {\n  defer { note \"off\" }\n  ask.name\n}";
    let mut w = world(rules);
    w.event("came", "");
    w.event("went", "");
    let kept = w.kept;
    assert_eq!(
        w.end(End::WaitingStand),
        ["run 1 stands", "give up 1", "2: note off (deferred)"]
    );
    assert!(!w.rules.is_over());
    // Nothing is set off any more, and an event that is awaited is answered.
    assert_eq!(w.event("came", ""), [""; 0]);
    assert_eq!(w.event("may", ""), ["answer 1: nothing"]);
    assert_eq!(w.rules.wake_at(), None);
    assert_eq!(w.ended(2, Ok(Value::None)), ["run 2 stopped"]);
    assert!(w.rules.is_over());
    assert_eq!(w.kept, kept);
    let mut again = w.starts_again(1.0, |_| {}).expect("the rules");
    assert_eq!(again.says(), ["run 1 of rule 0 goes on"]);
    let all = ["keep house.cotl", "1: note out (deferred)"];
    assert_eq!(again.end(End::All), all);
    assert_eq!(again.ended(1, Ok(Value::None)), ["run 1 stopped"]);
    assert!(again.rules.is_over());
}

#[test]
fn a_set_or_a_wait_past_what_the_place_keeps_fails() {
    let mut made = Made::of(
        "keep text = \"\"\non came { set text = event.text }\non went { wait 1h; note \"never\" }",
    );
    made.place =
        r#"{"place": "test", "level": 2, "packs": ["t", "clock"], "keeps": true, "units": 100000, "calls": 1000,
                     "limits": {"kept": 60}}"#
            .into();
    let mut w = made.starts().unwrap_or_else(|why| panic!("{why}"));
    let long = format!("{{text: f\"{}\"}}", "x".repeat(60));
    let said = w.event("came", &long);
    assert!(said[1].starts_with("run 1 failed: limit: "), "{said:?}");
    assert_eq!(said.len(), 2, "{said:?}");
    let said = w.event("went", "");
    assert!(said[1].starts_with("run 2 failed: limit: "), "{said:?}");
    assert_eq!(said.len(), 2, "{said:?}");
    assert_eq!(w.event("came", "{text: \"short\"}").len(), 3);
}

#[test]
fn a_file_of_the_rules_is_there_as_it_was_read() {
    let w = world("on came { note \"a\" }");
    let loaded = w.rules.loaded("house.cotl").expect("the file");
    assert_eq!(loaded.rules().len(), 1);
    assert!(w.rules.loaded("other.cotl").is_none());
}

#[test]
fn files_with_errors_and_a_clock_that_is_asked_wrongly_set_nothing_off() {
    let mut made = Made::of("on came { nots \"a\" }");
    made.files
        .push(("other.cotl".into(), "example 1 + 1 == 3".into()));
    match made.starts() {
        Err(NotRead::Files(files)) => {
            let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
            assert_eq!(names, ["house.cotl", "other.cotl"]);
        }
        other => panic!("both files are told: {:?}", other.map(|_| "they were read")),
    }
    let wrong = Made::of("let a = 1\non clock.at \"8:30\" { note \"a\" }").starts();
    let why = wrong.map(|_| "it was read").unwrap_err().to_string();
    assert_eq!(
        why,
        "house.cotl:2: on clock.at \"8:30\": `clock.at` is asked for a time of day, as `clock.at \"08:30\"`"
    );
}

#[test]
fn a_place_that_keeps_nothing_is_given_no_state() {
    let mut made = Made::of("on came { wait 1s; note \"a\" }");
    made.place =
        r#"{"place": "test", "level": 2, "packs": ["t", "clock"], "units": 100000, "calls": 1000}"#
            .into();
    let mut w = made.starts().unwrap_or_else(|why| panic!("{why}"));
    assert_eq!(w.event("came", ""), ["run 1 of rule 0 begins"]);
    assert_eq!(w.after(1.0), ["1: note a"]);
}

#[test]
fn a_wait_until_with_no_time_ends_at_once() {
    let mut w = world("on came {\n  wait until door up to 0s else { note \"late\" }\n}");
    w.is("door", Value::bool(false));
    let said = w.event("came", "");
    assert_eq!(said, ["run 1 of rule 0 begins", "1: note late"]);
}

#[test]
fn a_wait_of_no_time_is_none() {
    let mut w = world("on came {\n  wait 0s\n  note \"a\"\n}");
    let said = w.event("came", "");
    assert_eq!(said, ["run 1 of rule 0 begins", "1: note a"]);
}

#[test]
fn a_deferred_step_that_goes_on_is_not_given_up() {
    let mut w = world("on came mode restart {\n  defer { note \"out\" }\n  note \"in\"\n}");
    w.event("came", "");
    let out = ["2: note out (deferred)"];
    assert_eq!(w.ended(1, Ok(Value::None)), out);
    assert_eq!(w.event("came", ""), [""; 0]);
    let said = w.ended(2, Ok(Value::None));
    assert_eq!(
        said[1..],
        ["run 2 of rule 0 begins", "3: note in"],
        "{said:?}"
    );
}

#[test]
fn a_wait_inside_a_stream_is_not_kept() {
    let mut w = at_level_3("on came {\n  for knock in knocks(\"gate\") { wait 1h }\n}");
    w.event("came", "");
    assert_eq!(w.element(2, Some("one")), [""; 0]);
    assert!(w.rules.wake_at().is_some());
}

#[test]
fn a_time_of_day_that_the_zone_has_passed_by_comes_at_once() {
    let mut w = world("on clock.at \"09:30\" { note event.time }");
    // The host sleeps from 08:00 to 08:45 in UTC, and wakes where it is 09:45. The
    // event was reckoned for 09:30 in UTC, which is still to come.
    w.hours_ahead(1);
    w.later(2700.0);
    assert_eq!(w.told(), ["run 1 of rule 0 begins", "1: note +2700s"]);
}

#[test]
fn the_time_that_has_passed_does_not_go_back() {
    let mut w = world("on came { wait 10s; note \"a\" }");
    w.event("came", "");
    w.after(4.0);
    w.told();
    w.made.passed -= 3_000_000;
    w.told();
    // A run that begins now waits from the last time that was told.
    assert_eq!(w.rules.wake_at().expect("the wait").0, 10_000_000);
    let mut again = world("on went mode parallel 9 { wait 10s; note \"a\" }");
    again.after(4.0);
    again.told();
    again.made.passed = 1_000_000;
    again.event("went", "");
    assert_eq!(again.rules.wake_at().expect("the wait").0, 14_000_000);
}

#[test]
fn what_was_due_first_is_done_first() {
    let mut w = world("on came { wait 5s; note \"five\" }\non came { wait 2s; note \"two\" }");
    w.event("came", "");
    w.later(60.0);
    let said = w.told();
    assert_eq!(
        said,
        [
            "keep house.cotl",
            "1: note two",
            "keep house.cotl",
            "2: note five"
        ]
    );
}

#[test]
fn runs_are_ended_in_the_order_in_which_they_began() {
    let mut w =
        world("on may mode restart { wait 1h }\non may mode restart when event.n > 1 { wait 1h }");
    w.event("may", "{n: 2}");
    w.event("may", "{n: 1}");
    let said = w.event("may", "{n: 2}");
    let ends: Vec<&String> = said
        .iter()
        .filter(|line| line.ends_with("stopped"))
        .collect();
    assert_eq!(ends, ["run 2 stopped", "run 3 stopped"], "{said:?}");
}

#[test]
fn a_wait_until_that_is_taken_up_looks_at_once() {
    let mut w = world("on came {\n  wait until door up to 1h\n  note \"open\"\n}");
    w.is("door", Value::bool(false));
    w.event("came", "");
    // The door opened with no host there to tell of it.
    w.is("door", Value::bool(true));
    let mut again = w.starts_again(60.0, |_| {}).expect("the rules");
    assert_eq!(again.says(), ["run 1 of rule 0 goes on"]);
    assert_eq!(again.told(), ["keep house.cotl", "1: note open"]);
}

#[test]
fn a_value_that_no_keep_names_is_let_go() {
    let mut w = world("keep n = 0\nkeep m = 0\non came { set n = 1; set m = 2 }");
    w.event("came", "");
    let without = |made: &mut Made| {
        made.files[0].1 = "keep m = 0\non came { note f\"{m}\" }".into();
    };
    let mut again = w.starts_again(0.0, without).expect("the rules");
    assert_eq!(again.says(), ["keep house.cotl"]);
    let with = |made: &mut Made| {
        made.files[0].1 = "keep n = 0\nkeep m = 0\non came { note f\"{n} {m}\" }".into();
    };
    let mut again = again.starts_again(0.0, with).expect("the rules");
    assert_eq!(again.says(), [""; 0]);
    assert_eq!(
        again.event("came", ""),
        ["run 1 of rule 0 begins", "1: note 0 2"]
    );
}

#[test]
fn a_value_that_is_more_than_the_place_keeps_is_made_smaller_step_by_step() {
    let rules = "keep text = \"\"\non came { set text = event.text }";
    let mut w = world(rules);
    let of = |count: usize| format!("{{text: \"{}\"}}", "x".repeat(count));
    w.event("came", &of(200));
    let less = |made: &mut Made| {
        let limit = r#""keeps": true, "limits": {"kept": 60}"#;
        made.place = made.place.replace(r#""keeps": true"#, limit);
    };
    let mut again = w.starts_again(0.0, less).expect("the rules");
    let said = again.event("came", &of(150));
    assert_eq!(
        said,
        ["run 1 of rule 0 begins", "run 1 done", "keep house.cotl"]
    );
    let said = again.event("came", &of(151));
    assert!(said[1].starts_with("run 2 failed: limit: "), "{said:?}");
}

/// Rules of two files read one fact, and a host whose fact is that of the file answers
/// each with its own.
#[test]
fn a_fact_is_read_for_a_rule_and_for_a_run_of_it() {
    struct Asked(Vec<(usize, Option<u64>)>);
    impl RuleFacts for Asked {
        fn fact(&mut self, by: Asker, name: &str, _: &[Value]) -> cotl_core::Fallible<Value> {
            assert_eq!(name, "level");
            self.0.push((by.rule, by.run));
            Ok(Value::Int(by.rule as i64))
        }
    }
    let mut made = Made::of("on came when level == 0 { wait until level > 0 up to 1h }");
    let other = "on came when level == 1 { note f\"{level}\" }";
    made.files.push(("other.cotl".into(), other.into()));
    let mut w = made.starts().unwrap_or_else(|why| panic!("{why}"));
    let mut facts = Asked(Vec::new());
    let now = |passed| Now {
        passed: Duration(passed),
        wall: Time::FIRST,
    };
    let came = occurrence("came", "", None);
    w.rules.event(came, now(0)).expect("an event");
    while w.rules.next_output(&mut facts).is_some() {}
    assert_eq!(facts.0, [(0, None), (0, Some(1)), (1, None), (1, Some(2))]);
    facts.0.clear();
    w.rules.facts_changed(now(1));
    while w.rules.next_output(&mut facts).is_some() {}
    assert_eq!(facts.0, [(0, Some(1))]);
}

/// The condition of a rule, its steps and a used file each ask with the file that the use is
/// written in. A host that does not know of such facts is asked as for any other.
#[test]
fn a_fact_of_a_file_is_read_with_its_name() {
    struct Of(Vec<String>);
    impl RuleFacts for Of {
        fn fact(&mut self, _: Asker, _: &str, _: &[Value]) -> cotl_core::Fallible<Value> {
            panic!("it is asked for with its file");
        }

        fn fact_of_file(
            &mut self,
            by: Asker,
            file: &str,
            name: &str,
        ) -> cotl_core::Fallible<Value> {
            self.0.push(format!("{} {file} {name}", by.rule));
            Ok(Value::text(file))
        }
    }
    struct Plain;
    impl RuleFacts for Plain {
        fn fact(&mut self, _: Asker, name: &str, _: &[Value]) -> cotl_core::Fallible<Value> {
            Ok(Value::text(name))
        }
    }
    let rules = "use \"lib.cotl\" as lib\non came when folder != \"\" { note lib.said() }";
    let starts = || {
        let mut made = Made::of(rules);
        let lib = "fn said() = f\"in {folder}\"";
        made.used.insert("lib.cotl".into(), lib.into());
        made.starts().unwrap_or_else(|why| panic!("{why}"))
    };
    fn notes(w: &mut World, facts: &mut dyn RuleFacts) -> Vec<String> {
        let now = Now {
            passed: Duration(0),
            wall: Time::FIRST,
        };
        let came = occurrence("came", "", None);
        w.rules.event(came, now).expect("an event");
        let mut notes = Vec::new();
        while let Some(output) = w.rules.next_output(facts) {
            if let Output::Call { args, .. } = output {
                notes.push(args.get_str("text").expect("a text").written());
            }
        }
        notes
    }
    let mut asked = Of(Vec::new());
    assert_eq!(notes(&mut starts(), &mut asked), ["\"in lib.cotl\""]);
    assert_eq!(asked.0, ["0 house.cotl folder", "0 lib.cotl folder"]);
    assert_eq!(notes(&mut starts(), &mut Plain), ["\"in folder\""]);
}

/// A host that does each note at once but for those that say `later`, and writes down what it
/// did and what it is told, in one order; and how often it was asked for one.
#[derive(Default)]
struct AtOnce(Vec<String>, usize);

impl RuleFacts for AtOnce {
    fn fact(&mut self, _: Asker, name: &str, _: &[Value]) -> cotl_core::Fallible<Value> {
        panic!("no fact `{name}`")
    }

    fn act(&mut self, by: Asker, act: &Act<'_>) -> Option<cotl_core::Fallible<Value>> {
        let Some(Value::Text(text)) = act.get("text") else {
            panic!("{act:?}")
        };
        self.1 += 1;
        if text.as_str() == "later" {
            return None;
        }
        let (run, line) = (by.run.expect("a run uses it"), act.at().line);
        let (rule, text) = (by.rule, text.as_str());
        (self.0).push(format!("{run}: rule {rule}, line {line} does {text}"));
        Some(Ok(Value::None))
    }
}

impl AtOnce {
    fn event(&mut self, rules: &mut Rules, now: Now) -> Vec<String> {
        rules
            .event(occurrence("came", "", None), now)
            .expect("an event");
        self.rest(rules, now)
    }

    fn rest(&mut self, rules: &mut Rules, now: Now) -> Vec<String> {
        while let Some(output) = rules.next_output(self) {
            self.0.push(Self::says(rules, output, now));
        }
        std::mem::take(&mut self.0)
    }

    fn says(rules: &mut Rules, output: Output, now: Now) -> String {
        match output {
            Output::Call {
                number, run, args, ..
            } => {
                rules.call_ended(number, Ok(Value::None), now);
                format!(
                    "{run}: call {}",
                    args.get_str("text").expect("a text").written()
                )
            }
            Output::Began { run, .. } => format!("{run}: begins"),
            Output::Ended { run, .. } => format!("{run}: ended"),
            Output::Keep { .. } => "keep".to_owned(),
            other => panic!("{other:?}"),
        }
    }
}

/// A host may do an action at once: no call is told of, and the run goes on. It is asked with
/// the rule and the run that use the action.
#[test]
fn an_action_that_the_host_does_at_once() {
    let mut w = world(
        "on came { note \"a\"; note \"later\"; note \"b\" }\non came {\n  defer { note \"c\" }\n  for x in [1, 2] { note f\"{x}\" }\n}",
    );
    let now = w.made.now();
    let mut host = AtOnce::default();
    assert_eq!(
        host.event(&mut w.rules, now),
        [
            "1: begins",
            "1: rule 0, line 1 does a",
            "1: call \"later\"",
            "1: rule 0, line 1 does b",
            "1: ended",
            "2: begins",
            "2: rule 1, line 4 does 1",
            "2: rule 1, line 4 does 2",
            "2: rule 1, line 3 does c",
            "2: ended",
        ]
    );
    // For the one that is done later as well it is asked once.
    assert_eq!(host.1, 6);
}

/// The same host, of which each call with the text `long` outlasts it.
#[derive(Default)]
struct WithLong(AtOnce);

impl RuleFacts for WithLong {
    fn fact(&mut self, _: Asker, name: &str, _: &[Value]) -> cotl_core::Fallible<Value> {
        panic!("no fact `{name}`")
    }

    fn act(&mut self, by: Asker, act: &Act<'_>) -> Option<cotl_core::Fallible<Value>> {
        self.0.act(by, act)
    }

    fn outlasts(&mut self, _: Asker, _: &str, args: &cotl_core::Record) -> bool {
        matches!(args.get_str("text"), Some(Value::Text(text)) if text.as_str() == "long")
    }
}

/// A call that outlasts the host is told of and never done at once: one that comes first, one
/// behind a state, and one beside another, whose run is not kept.
#[test]
fn a_call_that_outlasts_the_host_is_not_done_at_once() {
    for (steps, said) in [
        (
            "note \"a\"; note \"long\"; note \"b\"",
            &[
                "1: rule 0, line 3 does a",
                "keep",
                "1: call \"long\"",
                "keep",
                "1: rule 0, line 3 does b",
            ][..],
        ),
        (
            "set n += 1; note \"long\"; note \"b\"",
            &[
                "keep",
                "1: call \"long\"",
                "keep",
                "1: rule 0, line 3 does b",
            ],
        ),
        (
            "set n += 1; note x each x in [\"long\", \"a\"] concurrent 2",
            &["keep", "1: call \"long\"", "1: rule 0, line 3 does a"],
        ),
    ] {
        let mut w = world(&format!("keep n = 0\non came {{\n  {steps}\n}}"));
        let now = w.made.now();
        let mut host = WithLong::default();
        w.rules
            .event(occurrence("came", "", None), now)
            .expect("an event");
        let mut told = Vec::new();
        while let Some(output) = w.rules.next_output(&mut host) {
            told.append(&mut host.0.0);
            told.push(AtOnce::says(&mut w.rules, output, now));
        }
        let all: Vec<&str> = (["1: begins"].iter().chain(said).chain(&["1: ended"]))
            .copied()
            .collect();
        assert_eq!(told, all, "{steps}");
    }
}

/// The host has the state of what was set before an action is done, as where each action is a
/// call. So it has for the first action behind a wait that the host wrote down. It is asked
/// for those actions as for the others.
#[test]
fn a_state_stands_before_an_action_that_is_done_at_once() {
    let mut w = world(
        "keep n = 0\non came {\n  note \"a\"\n  set n += 1\n  note \"b\"\n  note \"c\"\n  wait 1s\n  note \"d\"\n  note \"e\"\n}",
    );
    let mut now = w.made.now();
    let mut host = AtOnce::default();
    assert_eq!(
        host.event(&mut w.rules, now),
        [
            "1: begins",
            "1: rule 0, line 3 does a",
            "keep",
            "1: rule 0, line 5 does b",
            "1: rule 0, line 6 does c",
            "keep",
        ]
    );
    now.passed = Duration(now.passed.0 + 1_000_000);
    w.rules.time_passed(now);
    assert_eq!(
        host.rest(&mut w.rules, now),
        [
            "keep",
            "1: rule 0, line 8 does d",
            "1: rule 0, line 9 does e",
            "1: ended",
        ]
    );
}

/// Behind a state the host is asked for each call in the order in which they stand, and what is
/// done later is a call as elsewhere.
#[test]
fn calls_side_by_side_behind_a_state_are_asked_for_in_order() {
    let mut w = world(
        "keep n = 0\non came {\n  set n += 1\n  note x each x in [\"a\", \"later\", \"b\"] concurrent 3\n  note \"c\"\n}",
    );
    let now = w.made.now();
    assert_eq!(
        AtOnce::default().event(&mut w.rules, now),
        [
            "1: begins",
            "keep",
            "1: rule 0, line 4 does a",
            "1: call \"later\"",
            "1: rule 0, line 4 does b",
            "1: rule 0, line 5 does c",
            "1: ended",
        ]
    );
}

/// Two calls that are done at once stand between the two rules, and the second rule sees
/// what they did.
#[test]
fn a_rule_is_looked_at_once_the_calls_before_it_are_done() {
    let mut w = world(
        "on came { note \"a\"; note \"b\" }\non came when door { note \"c\" }\non came when not door { note \"d\" }",
    );
    w.is("door", Value::bool(false));
    w.gives("note", Ok(Value::None));
    w.opens_at = Some("b".into());
    let said = w.event("came", "");
    let notes: Vec<&String> = said.iter().filter(|line| line.contains("note")).collect();
    assert_eq!(notes, ["1: note a", "2: note b", "3: note c"], "{said:?}");
}

#[test]
fn a_call_that_the_host_has_not_taken_is_not_given_up_and_never_begun() {
    let mut w = world("on came { note \"a\" }");
    let came = occurrence("came", "", None);
    let now = w.made.now();
    w.rules.event(came, now).expect("an event");
    // The run begins, and the host ends before it takes the call.
    assert_eq!(w.next().as_deref(), Some("run 1 of rule 0 begins"));
    assert_eq!(w.end(End::All), ["run 1 stopped"]);
    let mut w = world("keep n = 0\non came { set n = 1; note \"a\" }");
    let came = occurrence("came", "", None);
    w.rules.event(came, now).expect("an event");
    assert_eq!(w.next().as_deref(), Some("run 1 of rule 0 begins"));
    assert_eq!(w.next().as_deref(), Some("keep house.cotl"));
    assert_eq!(w.end(End::All), ["run 1 stopped"]);
}

#[test]
fn a_host_that_ends_lets_its_runs_go_on_to_where_they_wait() {
    let rules = "on came mode queue 2 { note \"a\"; defer { note \"out\" }; wait 1h }\non clock.tick 1s { note \"tick\" }";
    let mut w = world(rules);
    w.event("came", "");
    w.event("came", "");
    assert_eq!(w.end(End::AsTheyWait), [""; 0]);
    assert!(!w.rules.is_over());
    // The clock sets nothing off, and neither does an event.
    assert_eq!(w.after(5.0), [""; 0]);
    assert_eq!(w.event("came", ""), [""; 0]);
    // The run waits, and stands in the state. The event behind it is let go.
    assert_eq!(
        w.ended(1, Ok(Value::None)),
        ["run 1 stands", "keep house.cotl"]
    );
    assert!(w.rules.is_over());
    let mut again = w.starts_again(3600.0, |_| {}).expect("the rules");
    assert_eq!(again.says(), ["run 1 of rule 0 goes on"]);

    // Where nothing is kept, the run is ended, and the next has its turn.
    let mut made = Made::of(rules);
    made.place = made.place.replace(r#""keeps": true"#, r#""keeps": false"#);
    let mut w = made.starts().unwrap_or_else(|why| panic!("{why}"));
    w.event("came", "");
    w.event("came", "");
    w.end(End::AsTheyWait);
    assert_eq!(w.event("came", ""), [""; 0]);
    assert_eq!(w.event("may", ""), ["answer 1: nothing"]);
    assert!(!w.rules.leaves_runs());
    assert_eq!(w.ended(1, Ok(Value::None)), ["2: note out (deferred)"]);
    // The run is being ended, and another waits its turn behind it.
    assert!(!w.rules.leaves_runs());
    let said = w.ended(2, Ok(Value::None));
    assert_eq!(
        said,
        ["run 1 stopped", "run 2 of rule 0 begins", "3: note a"]
    );
    assert!(!w.rules.is_over());
    w.ended(3, Ok(Value::None));
    // Nothing is left but the deferred steps of the last.
    assert!(w.rules.leaves_runs());
    assert_eq!(w.ended(4, Ok(Value::None)), ["run 2 stopped"]);
    assert!(w.rules.is_over() && !w.rules.leaves_runs());
}

/// A host gives a time to the deferred steps that are left, and none to a run that is on
/// its way still.
#[test]
fn a_run_that_goes_on_is_not_one_that_is_being_ended() {
    let mut made = Made::of("on came { defer { note \"out\" }; wait 1h }\non went { note \"a\" }");
    made.place = made.place.replace(r#""keeps": true"#, r#""keeps": false"#);
    let mut w = made.starts().unwrap_or_else(|why| panic!("{why}"));
    w.event("came", "");
    w.event("went", "");
    assert_eq!(w.end(End::AsTheyWait), ["2: note out (deferred)"]);
    assert!(!w.rules.leaves_runs());
    assert_eq!(w.ended(1, Ok(Value::None)), ["run 2 done"]);
    assert!(w.rules.leaves_runs());
}

#[test]
fn a_host_that_waits_no_longer_lets_its_runs_go_where_they_stand() {
    let mut w = world("on may { defer { note \"out\" }; note \"in\" }");
    w.event("may", "");
    assert_eq!(w.end(End::All), ["give up 1", "2: note out (deferred)"]);
    // What ends less than before ends nothing.
    assert_eq!(w.end(End::WaitingStand), [""; 0]);
    let said = w.end(End::AtOnce);
    assert_eq!(said, ["give up 2", "run 1 stopped", "answer 1: nothing"]);
    assert!(w.rules.is_over());
    assert_eq!(w.ended(2, Ok(Value::None)), [""; 0]);
}

/// The host tells several things before it comes for what is to be done.
#[test]
fn what_the_host_tells_together_is_taken_in_its_order() {
    // The calls of two runs have ended: the one whose end was told first goes on first.
    let mut w = world("on came mode parallel 2 { note \"a\"; note f\"{event.n}\" }");
    w.event("came", "{n: 1}");
    w.event("came", "{n: 2}");
    let now = w.made.now();
    w.rules.call_ended(2, Ok(Value::None), now);
    w.rules.call_ended(1, Ok(Value::None), now);
    assert_eq!(w.says(), ["3: note 2", "4: note 1"]);

    // An event came and the host ended: nothing is set off, and who waits for an answer
    // has one.
    let mut w = world("on may when event.gone { note \"a\" }\non may { note \"b\" }");
    w.rules
        .event(occurrence("may", "", None), now)
        .expect("an event");
    let awaited = occurrence("may", "", None);
    let awaited = awaited.id(Value::Int(7)).awaited(true);
    w.rules.event(awaited, now).expect("an event");
    let said = w.end(End::All);
    let answers = said.iter().filter(|line| line.starts_with("answer"));
    assert!(answers.count() >= 1, "{said:?}");
    assert!(
        !said
            .iter()
            .any(|line| line.contains("begins") || line.contains("fails")),
        "{said:?}"
    );
}

/// A run that is ended is told so before it has an answer, and has none to what it gave
/// up by that.
#[test]
fn a_run_that_is_ended_has_the_answers_of_its_deferred_steps_alone() {
    let mut w = world("on came { defer { note \"out\" }; note \"in\" }");
    w.event("came", "");
    let now = w.made.now();
    w.rules.call_ended(1, Ok(Value::text("in")), now);
    assert_eq!(w.end(End::All), ["2: note out (deferred)"]);
    assert_eq!(w.ended(2, Ok(Value::None)), ["run 1 stopped"]);

    // The answer to a call of a deferred step came before the end, or after it: the rest
    // of that `defer` is done, and no step behind its block.
    let rules =
        "on came {\n  if true { defer { note \"one\"; note \"two\" } }\n  note \"behind\"\n}";
    for before in [true, false] {
        let mut w = world(rules);
        w.event("came", "");
        if before {
            w.rules.call_ended(1, Ok(Value::None), now);
            w.rules.end(End::All, now);
        } else {
            w.rules.end(End::All, now);
            w.rules.call_ended(1, Ok(Value::None), now);
        }
        assert_eq!(w.says(), ["2: note two (deferred)"], "{before}");
        // Told at once with what ends the run a second time.
        w.rules.end(End::All, now);
        w.rules.call_ended(2, Ok(Value::None), now);
        assert_eq!(w.says(), ["run 1 stopped"], "{before}");
    }
    let mut w = world("on came {\n  if true { defer { note \"one\" } }\n  note \"behind\"\n}");
    w.event("came", "");
    w.rules.end(End::All, now);
    w.rules.call_ended(1, Ok(Value::None), now);
    assert_eq!(w.says(), ["run 1 stopped"]);
}

/// A run that is kept as it waits is let go with its state where the host ends it all.
#[test]
fn a_run_that_is_let_go_is_no_longer_in_the_state() {
    for how in [End::All, End::AtOnce] {
        let mut w = world("on came { wait 1h; note \"late\" }");
        w.event("came", "");
        assert_eq!(w.end(how), ["run 1 stopped", "keep house.cotl"], "{how:?}");
        let mut again = w.starts_again(10.0, |_| {}).expect("the rules");
        assert_eq!(again.after(7200.0), [""; 0]);
    }
}

/// What a run awaits when it finds the word of its host is given up, and so is what a
/// run finds that was taken up.
#[test]
fn what_a_run_awaits_when_it_finds_the_word_is_given_up() {
    static WORD: AtomicBool = AtomicBool::new(false);
    let computes = "for i in range(1000) { for j in range(1000) { let k = j } }";
    let mut made = Made::of(&format!(
        "action work(n: int) {{\n  note f\"{{n}}\"\n  if n == 2 {{ {computes} }}\n}}\non came {{ work n=i each i in [1, 2] concurrent 2 }}\non went {{\n  wait 1h\n  {computes}\n}}"
    ));
    made.place = made
        .place
        .replace(r#""units": 100000"#, r#""parallel": 2, "units": 100000000"#);
    made.stop = Some((&WORD).into());
    let mut w = made.starts().unwrap_or_else(|why| panic!("{why}"));
    assert_eq!(
        w.event("came", ""),
        ["run 1 of rule 0 begins", "1: note 1", "2: note 2"]
    );
    WORD.store(true, Ordering::Relaxed);
    assert_eq!(w.ended(2, Ok(Value::None)), ["give up 1", "run 1 stopped"]);

    assert_eq!(
        w.event("went", ""),
        ["run 2 of rule 1 begins", "keep house.cotl"]
    );
    let mut again = w.starts_again(10.0, |_| {}).expect("the rules");
    assert_eq!(again.says(), ["run 1 of rule 1 goes on"]);
    WORD.store(true, Ordering::Relaxed);
    let said = again.after(3600.0);
    assert_eq!(said, ["run 1 stopped", "keep house.cotl"]);
    assert!(!WORD.load(Ordering::Relaxed));
}

/// Where the runs are only worked out, the state is read, and is left as it is.
#[test]
fn a_state_is_read_and_left_where_the_runs_are_worked_out() {
    let mut w = world("keep n = 0\non came { set n += 1; note f\"{n}\"; wait 1h; note \"late\" }");
    w.gives("note", Ok(Value::None));
    w.event("came", "");
    let mut again = w
        .starts_again(7200.0, |made| made.worked_out = true)
        .expect("the rules");
    assert_eq!(again.says(), [""; 0]);
    let said = again.event("came", "");
    let notes: Vec<&str> = said.iter().map(String::as_str).collect();
    assert_eq!(
        notes,
        [
            "run 1 of rule 0 begins",
            "1: note 2",
            "2: note late",
            "run 1 done"
        ]
    );
    assert_eq!(again.kept, 0);
}

#[test]
fn a_run_that_computes_finds_the_word_of_its_host() {
    static WORD: AtomicBool = AtomicBool::new(false);
    let mut made = Made::of(
        "on came {\n  defer { note \"out\" }\n  for i in range(1000) { for j in range(1000) { let k = j } }\n}\non went { note \"other\" }",
    );
    made.place = made
        .place
        .replace(r#""units": 100000"#, r#""units": 100000000"#);
    made.stop = Some((&WORD).into());
    let mut w = made.starts().unwrap_or_else(|why| panic!("{why}"));
    WORD.store(true, Ordering::Relaxed);
    let said = w.event("came", "");
    assert_eq!(said, ["run 1 of rule 0 begins", "1: note out (deferred)"]);
    assert!(!WORD.load(Ordering::Relaxed), "the run puts the word back");
    assert_eq!(w.end(End::All), [""; 0]);
    assert_eq!(w.ended(1, Ok(Value::None)), ["run 1 stopped"]);
}

#[test]
fn a_run_that_is_worked_out_waits_for_nothing() {
    let mut made = Made::of(
        "on came every 10s when event.n == 1 {\n  wait 1h\n  wait until door up to 1h else { note \"late\" }\n}\non came { wait 1s; note \"a\" }",
    );
    made.worked_out = true;
    let mut w = made.starts().unwrap_or_else(|why| panic!("{why}"));
    w.is("door", Value::bool(false));
    w.gives("note", Ok(Value::None));
    let said = w.event("came", "{n: 1}");
    assert_eq!(
        said,
        [
            "run 1 of rule 0 begins",
            "1: note late",
            "run 1 done",
            "run 2 of rule 1 begins",
            "2: note a",
            "run 2 done"
        ]
    );
}

#[test]
fn a_run_for_which_the_host_holds_something_is_not_kept() {
    let mut w = world("on came { note \"a\"; wait 1h }");
    w.event("came", "");
    w.rules.holds(1, true);
    assert_eq!(w.ended(1, Ok(Value::None)), [""; 0]);
    assert_eq!(w.end(End::WaitingStand), ["run 1 stopped"]);
    let mut w = world("on came { note \"a\"; wait 1h }");
    w.event("came", "");
    w.rules.holds(1, true);
    w.rules.holds(1, false);
    assert_eq!(w.ended(1, Ok(Value::None)), ["keep house.cotl"]);
}

/// What the host calls an event comes back with its run, also of one that waited its
/// turn, and with a condition that failed.
#[test]
fn an_event_comes_back_as_the_host_called_it() {
    let mut w =
        world("on came mode queue 1 { note \"a\" }\non went when event.gone { note \"b\" }");
    let now = w.made.now();
    let mut said = Vec::new();
    for (id, name) in [("one", "came"), ("two", "came"), ("three", "went")] {
        let came = occurrence(name, "", None);
        let came = came.id(Value::text(id));
        w.rules.event(came, now).expect("an event");
    }
    while let Some(output) = w.rules.next_output(&mut NoFacts) {
        let event = match output {
            Output::Call { number, .. } => {
                w.rules.call_ended(number, Ok(Value::None), now);
                continue;
            }
            Output::Began { run, event, .. } => (run, event),
            Output::ConditionFailed { rule, event, .. } => (rule as u64 + 10, event),
            _ => continue,
        };
        let (Value::Text(id), of) = (event.1, event.0) else {
            panic!("the event is a text");
        };
        said.push(format!("{of} {}", id.as_str()));
    }
    assert_eq!(said, ["1 one", "2 two", "11 three"]);
}

/// A loop of calls that end at once asks the host for one after the other, and holds no
/// more of them than one.
#[test]
fn a_loop_of_calls_that_end_at_once_goes_on() {
    let mut w = world("on came { for i in range(500) { note f\"{i}\" } }");
    w.gives("note", Ok(Value::None));
    let said = w.event("came", "");
    assert_eq!(said.len(), 502);
    assert_eq!(said[500], "500: note 499");
}

/// Rules that keep the newest heat of the event, and tell of one that has stood for five
/// minutes, as the page of the first rule has them.
const HEAT: &str = "keep heat = 0\n\
    on came { set heat = event.n }\n\
    on came held 5m when heat > 80 { note f\"it is {heat}\" }";

/// What was said of the runs of one rule.
fn of_rule(said: &[String], rule: usize) -> usize {
    let begins = format!("of rule {rule} begins");
    said.iter().filter(|line| line.ends_with(&begins)).count()
}

#[test]
fn a_held_ends_where_a_rule_sets_the_kept_value_that_it_reads() {
    // The host never says that a fact has changed, and gives no interval either.
    let mut w = world(HEAT);
    let said = w.event("came", "{n: 84}");
    assert_eq!(of_rule(&said, 1), 1, "{said:?}");
    // It falls after ten seconds, and is high again shortly before the five minutes.
    let said = w.later(10.0).event("came", "{n: 60}");
    assert!(said.contains(&"run 2 done".to_owned()), "{said:?}");
    assert_eq!(of_rule(&said, 1), 0, "{said:?}");
    let said = w.later(280.0).event("came", "{n: 84}");
    assert_eq!(of_rule(&said, 1), 1, "{said:?}");
    let said = w.after(10.0);
    assert!(!said.iter().any(|line| line.contains("note")), "{said:?}");
    let said = w.after(290.0);
    assert!(said.contains(&"1: note it is 84".to_owned()), "{said:?}");
}

#[test]
fn a_held_ends_though_its_value_was_another_for_one_event_alone() {
    // Both come at one moment, as two lines that a source writes at once, at a host that
    // looks every so often: at no look of its own would the value be the low one.
    let mut made = Made::of(HEAT);
    made.look_every = Some(1);
    let mut w = made.starts().expect("the rules");
    w.event("came", "{n: 84}");
    let low = w.later(200.0).event("came", "{n: 60}");
    assert!(low.contains(&"run 2 done".to_owned()), "{low:?}");
    let high = w.event("came", "{n: 84}");
    assert_eq!(of_rule(&high, 1), 1, "{high:?}");
    let said = w.after(299.0);
    assert!(!said.iter().any(|line| line.contains("note")), "{said:?}");
    let said = w.after(1.0);
    assert!(said.contains(&"1: note it is 84".to_owned()), "{said:?}");
}

#[test]
fn a_held_looks_before_the_run_that_set_its_value_goes_on_with_an_answer() {
    // The host answers the call at once, and the run sets the value back after it.
    let mut w = world(
        "keep open = false\n\
         on came { set open = true }\n\
         on came held 5m when open { note \"open\" }\n\
         on went { set open = false; note \"went\"; set open = true }",
    );
    w.gives("note", Ok(Value::None));
    w.event("came", "");
    let said = w.event("went", "");
    assert!(said.contains(&"run 2 done".to_owned()), "{said:?}");
}

#[test]
fn a_held_looks_when_the_deferred_step_of_a_run_that_is_ended_sets_its_value() {
    // The second `went` ends the run of the first, whose deferred step sets the value. The
    // `came` behind it, which the host tells at once, sets it back.
    let mut w = world(
        "keep open = false\n\
         on came { set open = true }\n\
         on came held 5m when open { note \"open\" }\n\
         on went mode restart { defer { set open = false }; wait 1h }",
    );
    w.event("came", "");
    w.event("went", "");
    let now = Now {
        passed: Duration(w.made.passed),
        wall: Time::FIRST,
    };
    let went = w.rules.event(occurrence("went", "", None), now);
    went.expect("an event of the place");
    let said = w.event("came", "");
    assert!(said.contains(&"run 2 done".to_owned()), "{said:?}");
}

#[test]
fn a_rule_finds_the_held_over_that_a_rule_before_it_ended_by_the_same_event() {
    // The condition of the run holds for its own event alone, and the rule has one run at
    // a time: the second event finds none that goes on.
    let mut w = world(
        "keep last = 0\non came { set last = event.n }\non came held 5m when last == event.n { note f\"{last}\" }",
    );
    w.event("came", "{n: 1}");
    let said = w.later(100.0).event("came", "{n: 2}");
    let at = |line: &str| said.iter().position(|of| of == line);
    let (over, next) = (at("run 2 done"), at("run 4 of rule 1 begins"));
    assert!(over.is_some() && over < next, "{said:?}");
    let said = w.after(300.0);
    assert!(said.contains(&"1: note 2".to_owned()), "{said:?}");
}

#[test]
fn a_wait_until_goes_on_where_another_run_sets_what_it_waits_for() {
    // The kept value may be that of a file that the rule's file uses.
    let uses = "use \"count.cotl\" as count\n\
        on went { wait until count.shown() == 2 up to 1h; note \"two\" }";
    let count = "keep n = 0\nfn shown() = n\non came { set n = n + 1 }";
    let mut made = Made::of(uses);
    made.files.push(("count.cotl".into(), count.into()));
    made.used.insert("count.cotl".into(), count.into());
    let mut w = made.starts().unwrap_or_else(|why| panic!("{why}"));
    w.event("went", "");
    let said = w.event("came", "");
    assert!(!said.iter().any(|line| line.contains("note")), "{said:?}");
    let said = w.event("came", "");
    assert!(said.contains(&"1: note two".to_owned()), "{said:?}");
}

#[test]
fn a_kept_value_that_is_set_to_what_it_was_lets_nobody_look() {
    // That the door has closed is seen where something lets the run look.
    let mut w = world(
        "keep n = 0\non came { set n = event.n }\non went held 5m when door and n < 9 { note \"open\" }",
    );
    w.is("door", Value::bool(true));
    w.event("came", "{n: 1}");
    w.event("went", "");
    w.is("door", Value::bool(false));
    let same = w.event("came", "{n: 1}");
    assert!(!same.contains(&"run 2 done".to_owned()), "{same:?}");
    let other = w.event("came", "{n: 2}");
    assert!(other.contains(&"run 2 done".to_owned()), "{other:?}");
}

#[test]
fn two_runs_that_wait_for_each_other_over_and_over_let_the_host_in_between() {
    // Each sets what the other waits for, at one moment. After a hundred looks of each the
    // host has its turn, and is asked to come again at once.
    let rules = "keep n = 0\n\
        on came { for i in range(9000) { wait until n % 2 == 0 up to 1h; set n = n + 1 } }\n\
        on came { for i in range(9000) { wait until n % 2 == 1 up to 1h; set n = n + 1 } }\n\
        on went { note f\"{n > 100}, {n < 1000}\" }";
    let mut w = world(rules);
    // The clock of a world stands at 0 until it is told otherwise.
    w.event("came", "");
    assert_eq!(w.rules.wake_at(), Some(Duration(0)));
    let said = w.event("went", "");
    assert!(said.contains(&"1: note true, true".to_owned()), "{said:?}");
    assert_eq!(w.rules.wake_at(), Some(Duration(0)));
}

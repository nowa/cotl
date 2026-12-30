//! What the answer to an event says of the rules that gave no judgement, and what ends when
//! nobody needs the answer any more.

use cotl_core::{Duration, Failure, FailureCode, Value};
use cotl_rules::End;

use super::world::{occurrence, world};

/// The lines that say an answer.
fn answers(said: &[String]) -> Vec<&str> {
    let lines = said.iter().map(String::as_str);
    lines.filter(|line| line.starts_with("answer")).collect()
}

fn text(text: &str) -> Result<Value, Box<Failure>> {
    Ok(Value::text(text))
}

const DENIES: &str = "{ ask.name event.n; return deny() }";

#[test]
fn a_rule_that_began_nothing_because_of_its_mode_is_busy() {
    for (mode, later) in [
        ("mode single", "answer 2: nothing (1 busy)"),
        ("mode parallel 1", "answer 2: nothing (1 busy)"),
    ] {
        let mut w = world(&format!("on may {mode} {DENIES}"));
        w.event("may", "{n: 1}");
        assert_eq!(w.event("may", "{n: 2}"), [later], "{mode}");
        // The first has its answer as before, and nothing was missed.
        assert_eq!(answers(&w.ended(1, text("Eve"))), ["answer 1: deny"]);
        // The rule is free again.
        w.event("may", "{n: 3}");
        assert_eq!(answers(&w.ended(2, text("Eve"))), ["answer 3: deny"]);
    }
}

/// Whoever sets such an event off waits. So each has a run of its own where the rule names no
/// mode, up to 64 of them, also where the rule watches an event without answers beside it.
#[test]
fn a_rule_without_a_mode_judges_64_events_side_by_side() {
    for events in ["may", "may, came", "came, may"] {
        let mut w = world(&format!("on {events} {{ ask.name event.n }}"));
        for n in 1..=64 {
            let said = w.event("may", &format!("{{n: {n}}}"));
            assert_eq!(answers(&said), [""; 0], "{events}: {n}");
            assert!(
                said.iter().any(|line| line.contains("ask.name")),
                "{said:?}"
            );
        }
        let said = w.event("may", "{n: 65}");
        assert_eq!(said.len(), 1, "{events}: {said:?}");
        assert!(
            said[0].starts_with("answer 65: nothing"),
            "{events}: {said:?}"
        );
    }
    // One for an event without answers alone stays `single`.
    let mut w = world("on came { ask.name }");
    assert!(!w.event("came", "").is_empty());
    assert_eq!(w.event("came", ""), [""; 0]);
}

#[test]
fn an_event_past_the_queue_is_busy() {
    let mut w = world(&format!("on may mode queue 1 {DENIES}"));
    w.event("may", "{n: 1}");
    assert_eq!(w.event("may", "{n: 2}"), [""; 0]);
    let said = w.event("may", "{n: 3}");
    assert_eq!(said, ["answer 3: nothing (1 busy)"]);
}

#[test]
fn an_event_that_waits_for_its_turn_is_busy_at_its_time_and_when_the_host_ends() {
    let rules = format!("on may mode queue 3 {DENIES}");
    let mut w = world(&rules);
    w.event("may", "{n: 1}");
    assert_eq!(w.event("may", "{n: 2}"), [""; 0]);
    // The first has begun, and is late. The second waits still.
    let said = w.after(5.0);
    assert_eq!(
        answers(&said),
        ["answer 1: nothing (1 late)", "answer 2: nothing (1 busy)"]
    );
    let mut w = world(&rules);
    w.event("may", "{n: 1}");
    w.event("may", "{n: 2}");
    let said = w.end(End::All);
    assert_eq!(
        answers(&said),
        ["answer 2: nothing (1 busy)", "answer 1: nothing (1 late)"]
    );
    let mut w = world(&rules);
    w.event("may", "{n: 1}");
    w.event("may", "{n: 2}");
    let said = w.end(End::AtOnce);
    assert_eq!(
        answers(&said),
        ["answer 2: nothing (1 busy)", "answer 1: nothing (1 late)"]
    );
}

#[test]
fn with_restart_the_run_that_is_ended_and_the_event_that_is_overtaken_are_busy() {
    let rules =
        "on may mode restart {\n  defer { note \"bye\" }\n  ask.name event.n\n  return deny()\n}";
    let mut w = world(rules);
    w.event("may", "{n: 1}");
    // The run of the first is ended for the second, and stays in its deferred step. The third
    // takes the turn of the second.
    let said = w.event("may", "{n: 2}");
    assert_eq!(answers(&said), [""; 0], "{said:?}");
    let said = w.event("may", "{n: 3}");
    assert_eq!(answers(&said), ["answer 2: nothing (1 busy)"]);
    // At their times the run that is being ended is no late one, and the third waits its turn.
    let said = w.after(5.0);
    assert_eq!(
        answers(&said),
        ["answer 1: nothing (1 busy)", "answer 3: nothing (1 busy)"]
    );

    let mut w = world(rules);
    w.event("may", "{n: 1}");
    w.event("may", "{n: 2}");
    let said = w.ended(2, text("done"));
    assert_eq!(answers(&said), ["answer 1: nothing (1 busy)"], "{said:?}");
    // The host ends while the third waits for the end of the second.
    w.event("may", "{n: 3}");
    let said = w.end(End::AtOnce);
    assert_eq!(
        answers(&said),
        ["answer 3: nothing (1 busy)", "answer 2: nothing (1 busy)"]
    );
}

#[test]
fn a_condition_and_a_run_that_fail_are_failed() {
    let mut w = world(
        "on may when event.n > 1 => deny()\non may { ask.name; return deny() }\non may { ask.name; return allow() }",
    );
    // A text has no order with a number: the condition of the first rule fails.
    let said = w.event("may", "{n: \"x\"}");
    assert!(said.iter().any(|line| line.contains("rule 0")), "{said:?}");
    let failure = Failure::new(FailureCode::Refused, "gone");
    assert_eq!(answers(&w.ended(1, Err(failure))), [""; 0]);
    // What a rule did answer is the answer, and how many failed stands beside it.
    let said = w.ended(2, text("Eve"));
    assert_eq!(answers(&said), ["answer 1: allow (2 failed)"]);
}

#[test]
fn a_rule_whose_answer_would_change_nothing_is_not_late() {
    // `deny` decides: what the second rule would give changes nothing.
    let mut w = world("on may { ask.name; return deny() }\non may { ask.name; return allow() }");
    w.event("may", "");
    assert_eq!(answers(&w.ended(1, text("Eve"))), ["answer 1: deny"]);
    // At the time of the event a rule that still goes on is late, with an answer too.
    let mut w = world("on may => allow()\non may { ask.name; return deny() }");
    w.event("may", "");
    assert_eq!(w.after(5.0), ["answer 1: allow (1 late)"]);
}

/// The host was late, and tells the end of a call after the time of the event. What the rule
/// answers then decides, so the other rule does not count as late.
#[test]
fn an_answer_that_decides_past_the_time_is_without_no_rule() {
    let mut w = world("on may { ask.name; return deny() }\non may { ask.name; return allow() }");
    w.event("may", "");
    let said = w.later(6.0).ended(1, text("Eve"));
    assert_eq!(answers(&said), ["answer 1: deny"], "{said:?}");
}

/// Another rule works for itself, and its state says nothing of the answer.
#[test]
fn only_a_rule_that_may_answer_is_counted() {
    for (rule, counts) in [
        ("on may { ask.name }", false),
        ("on may { ask.name; return none }", false),
        ("on may { ask.name; if door { return none } }", false),
        ("on may held 1s when door { note \"x\" }", false),
        // What an action gives that the rule uses is not the answer of the rule.
        ("on may { _asks }", false),
        ("on may, came { ask.name; note \"x\" }", false),
        // What it gives is for nobody, since one of its events takes no answer.
        ("on may, came { _asks as it; return it }", false),
        ("on may { ask.name; return allow() }", true),
        ("on may { ask.name; if door { return deny() } }", true),
        (
            "on may { defer { note \"x\" }; _asks as it; return it }",
            true,
        ),
        ("on may { ask.name else { return deny() } }", true),
        ("on may held 9s when door => deny()", true),
        ("on may held 9s when door => none", true),
    ] {
        // The second event is passed over.
        let events = if rule.starts_with("on may, came") {
            "on may, came"
        } else {
            "on may"
        };
        let of = rule.replacen(events, &format!("{events} mode single"), 1);
        let mut w = world(&format!(
            "action _asks() {{\n  ask.name as who\n  return {{answer: \"allow\"}}\n}}\n{of}"
        ));
        w.is("door", Value::bool(true));
        assert_eq!(w.rules.rules()[0].head.may_answer, counts, "{rule}");
        let first = w.event("may", "");
        assert!(!first.is_empty(), "{rule}");
        let said = w.event("may", "");
        let wanted = if counts {
            "answer 2: nothing (1 busy)"
        } else {
            "answer 2: nothing"
        };
        assert_eq!(answers(&said), [wanted], "{rule}: {said:?}");
        let said = w.end(End::AtOnce);
        let wanted = if counts {
            "answer 1: nothing (1 late)"
        } else {
            "answer 1: nothing"
        };
        assert_eq!(answers(&said), [wanted], "{rule}: {said:?}");
    }
}

/// An event of which the rules were told, and which nobody looked at before the host ended.
#[test]
fn an_event_that_no_rule_saw_before_the_end_says_so() {
    let mut w = world(&format!("on may {DENIES}\non may {{ note \"x\" }}"));
    let came = occurrence("may", "{n: 1}", None).id(Value::Int(1));
    assert!(w.rules.event(came, w.made.now()).expect("an event"));
    assert_eq!(answers(&w.end(End::All)), ["answer 1: nothing (1 late)"]);
    let came = occurrence("may", "{n: 2}", None).id(Value::Int(2));
    assert!(w.rules.event(came, w.made.now()).expect("an event"));
    assert_eq!(answers(&w.says()), ["answer 2: nothing (1 late)"]);
}

#[test]
fn a_cancel_ends_the_runs_that_were_for_the_answer_and_no_other() {
    let mut w = world(
        "on may {\n  defer { note \"bye\" }\n  ask.name \"one\"\n  note \"never\"\n  return deny()\n}\non may { ask.name \"two\"; note \"deployed\" }\non came { ask.name \"three\" }",
    );
    w.event("came", "");
    w.event("may", "");
    // The answer is said at once, and says nothing of what was missed. The deferred step is
    // done, and the run has ended as stopped. The rule that deploys goes on.
    let said = w.cancels(1);
    assert_eq!(
        said,
        ["answer 1: nothing", "give up 2", "4: note bye (deferred)"]
    );
    assert_eq!(w.ended(4, text("")), ["run 2 stopped"]);
    assert_eq!(w.ended(3, text("Bob")), ["5: note deployed"]);
    assert_eq!(w.ended(5, text("")), ["run 3 done"]);
    assert_eq!(w.ended(1, text("Ann")), ["run 1 done"]);
    // There is one answer to an event: its time comes, and it has been answered.
    assert_eq!(w.after(9.0), [""; 0]);
}

#[test]
fn a_cancel_frees_the_place_that_the_run_had_in_the_mode() {
    // The next event begins its run, where the one before would have been in its way.
    let mut w = world(&format!("on may {DENIES}"));
    w.event("may", "{n: 1}");
    assert_eq!(
        w.cancels(1),
        ["answer 1: nothing", "give up 1", "run 1 stopped"]
    );
    let said = w.event("may", "{n: 2}");
    assert_eq!(said, ["run 2 of rule 0 begins", "2: ask.name 2"]);
    // An event that waits its turn is taken out, and the one behind it moves up.
    let mut w = world(&format!("on may mode queue 3 {DENIES}"));
    for n in 1..4 {
        w.event("may", &format!("{{n: {n}}}"));
    }
    assert_eq!(w.cancels(2), ["answer 2: nothing"]);
    let said = w.ended(1, text("Eve"));
    assert_eq!(answers(&said), ["answer 1: deny"]);
    assert!(said.contains(&"2: ask.name 3".to_owned()), "{said:?}");
    // The one whose run goes on is ended, and the next has its turn.
    let mut w = world(&format!("on may mode queue 3 {DENIES}"));
    w.event("may", "{n: 1}");
    w.event("may", "{n: 2}");
    let said = w.cancels(1);
    assert_eq!(said[0], "answer 1: nothing");
    assert!(said.contains(&"2: ask.name 2".to_owned()), "{said:?}");
    // With `restart`, the event that was to follow is taken out, and the run that was being
    // ended for it ends.
    let mut w = world(
        "on may mode restart {\n  defer { note \"bye\" }\n  ask.name event.n\n  return deny()\n}",
    );
    w.event("may", "{n: 1}");
    w.event("may", "{n: 2}");
    assert_eq!(w.cancels(2), ["answer 2: nothing"]);
    let said = w.ended(2, text(""));
    assert_eq!(said, ["run 1 stopped", "answer 1: nothing (1 busy)"]);
}

#[test]
fn a_cancel_of_an_event_that_waits_for_no_answer_is_passed_over() {
    let mut w = world(&format!("on may {DENIES}"));
    assert_eq!(w.cancels(1), [""; 0]);
    w.event("may", "{n: 1}");
    let now = w.made.now();
    // Whether there was one is what the host is told.
    assert!(!w.rules.cancel(&Value::text("1"), now));
    assert!(!w.rules.cancel(&Value::Int(2), now));
    assert!(w.rules.cancel(&Value::Int(1), now));
    assert!(!w.rules.cancel(&Value::Int(1), now));
    assert_eq!(
        w.says(),
        ["answer 1: nothing", "give up 1", "run 1 stopped"]
    );
    // One that was answered at its time goes on, as every run does that outlasts its answer.
    w.event("may", "{n: 2}");
    assert_eq!(answers(&w.after(5.0)), ["answer 2: nothing (1 late)"]);
    assert_eq!(w.cancels(2), [""; 0]);
    assert_eq!(w.ended(2, text("Eve")), ["run 2 done"]);
}

/// The host cancels before the rules have looked at the event at all.
#[test]
fn a_cancel_before_the_rules_were_asked_begins_nothing_for_the_answer() {
    let mut w = world(&format!(
        "on may {DENIES}\non may {{ note \"seen\" }}\non came {{ note \"came\" }}"
    ));
    let now = w.made.now();
    let came = occurrence("came", "", None);
    assert!(!w.rules.event(came, now).expect("an event"));
    let came = occurrence("may", "{n: 1}", None).id(Value::Int(1));
    assert!(w.rules.event(came, now).expect("an event"));
    assert!(w.rules.cancel(&Value::Int(1), now));
    assert_eq!(
        w.says(),
        [
            "answer 1: nothing",
            "run 1 of rule 2 begins",
            "1: note came",
            "run 2 of rule 1 begins",
            "2: note seen",
        ]
    );
}

/// The host tells a time with a cancel, as with everything: what is due by then is done.
#[test]
fn what_is_due_at_a_cancel_is_done() {
    let mut w = world(&format!(
        "on came {{ wait 3s; note \"due\" }}\non may {DENIES}"
    ));
    w.event("came", "");
    w.event("may", "{n: 1}");
    let said = w.later(3.0).cancels(1);
    assert!(said.contains(&"2: note due".to_owned()), "{said:?}");
}

/// A run that waits for a time or for a value ends at a cancel as well, at once.
#[test]
fn a_cancel_ends_a_wait() {
    for steps in ["wait 3s", "wait until door up to 3s else pass"] {
        let mut w = world(&format!("on may {{ {steps}; return deny() }}"));
        w.is("door", Value::bool(false));
        let said = w.event("may", "");
        assert_eq!(answers(&said), [""; 0], "{said:?}");
        let said = w.cancels(1);
        assert!(
            said.contains(&"run 1 stopped".to_owned()),
            "{steps}: {said:?}"
        );
        assert_eq!(w.rules.wake_at(), None::<Duration>, "{steps}");
    }
}

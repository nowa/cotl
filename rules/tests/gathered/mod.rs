//! Events whose pack says that they `gather`: what they list is not lost to a run that goes
//! on.

use cotl_core::Value;
use cotl_rules::End;

use super::world::{Made, World, occurrence};

/// A rule that notes what an event lists, in one call that a test ends.
const NOTES: &str = "{ note f\"{event_name}: {join(event.at, \" \")}\" }";

fn asking(rules: &str) -> World {
    let mut made = Made::of(&rules.replace("NOTES", NOTES).replace("{event_name}", "at"));
    made.says_why_not = true;
    made.place = made.place.replace("\"keeps\": true, ", "");
    made.starts().unwrap_or_else(|why| panic!("{why}\n{rules}"))
}

fn at(w: &mut World, name: &str, paths: &str) -> Vec<String> {
    let list: Vec<String> = paths.split(' ').map(|path| format!("{path:?}")).collect();
    w.event(name, &format!("{{at: [{}]}}", list.join(", ")))
}

fn named(w: &mut World, name: &str, id: i64, fields: &str) -> Vec<String> {
    let now = w.made.now();
    let of = occurrence(name, fields, None);
    w.rules
        .event(of.id(Value::Int(id)), now)
        .expect("the event");
    w.says()
}

fn done(w: &mut World, call: u64) -> Vec<String> {
    w.ended(call, Ok(Value::None))
}

#[test]
fn what_comes_while_a_run_goes_on_sets_the_rule_off_once() {
    let mut w = asking("on saw NOTES");
    assert_eq!(
        at(&mut w, "saw", "a"),
        ["run 1 of rule 0 begins", "1: note at: a"]
    );
    for paths in ["c b", "a c", "d"] {
        assert_eq!(at(&mut w, "saw", paths), ["not rule 0 for 0: Joined"]);
    }
    assert_eq!(
        done(&mut w, 1),
        [
            "run 1 done",
            "run 2 of rule 0 begins",
            "2: note at: c b a d"
        ]
    );
    assert_eq!(done(&mut w, 2), ["run 2 done"]);
    assert_eq!(
        at(&mut w, "saw", "e"),
        ["run 3 of rule 0 begins", "3: note at: e"]
    );
}

#[test]
fn past_the_places_of_a_queue_one_event_waits() {
    let mut w = asking("on saw mode queue 1 NOTES");
    at(&mut w, "saw", "a");
    assert_eq!(at(&mut w, "saw", "b"), ["not rule 0 for 0: Waits"]);
    assert_eq!(at(&mut w, "saw", "c"), ["not rule 0 for 0: Joined"]);
    assert_eq!(at(&mut w, "saw", "d"), ["not rule 0 for 0: Joined"]);
    let next = done(&mut w, 1);
    assert_eq!(
        next,
        ["run 1 done", "run 2 of rule 0 begins", "2: note at: b"]
    );
    // There is a place again, and an event is joined still to the one that waits.
    assert_eq!(at(&mut w, "saw", "e"), ["not rule 0 for 0: Joined"]);
    let next = done(&mut w, 2);
    assert_eq!(
        next,
        ["run 2 done", "run 3 of rule 0 begins", "3: note at: c d e"]
    );
}

#[test]
fn past_the_runs_of_parallel_one_event_waits_for_the_first_that_ends() {
    let mut w = asking("on saw mode parallel 2 NOTES");
    at(&mut w, "saw", "a");
    at(&mut w, "saw", "b");
    assert_eq!(at(&mut w, "saw", "c"), ["not rule 0 for 0: Joined"]);
    assert_eq!(at(&mut w, "saw", "d"), ["not rule 0 for 0: Joined"]);
    let next = done(&mut w, 2);
    assert_eq!(
        next,
        ["run 2 done", "run 3 of rule 0 begins", "3: note at: c d"]
    );
    assert_eq!(done(&mut w, 1), ["run 1 done"]);
    assert_eq!(done(&mut w, 3), ["run 3 done"]);
}

#[test]
fn a_run_that_restart_ends_hands_its_elements_on() {
    let mut w =
        asking("on saw mode restart { defer { note \"out\" }\n  note join(event.at, \" \") }");
    at(&mut w, "saw", "a");
    assert_eq!(
        at(&mut w, "saw", "b"),
        ["give up 1", "2: note out (deferred)"]
    );
    assert_eq!(at(&mut w, "saw", "c a"), ["not rule 0 for 0: Joined"]);
    let next = done(&mut w, 2);
    assert_eq!(
        next,
        ["run 1 stopped", "run 2 of rule 0 begins", "3: note a b c"]
    );
    // And once more: the run that is ended had them all.
    at(&mut w, "saw", "d");
    let next = done(&mut w, 4);
    assert_eq!(
        next,
        ["run 2 stopped", "run 3 of rule 0 begins", "5: note a b c d"]
    );
}

#[test]
fn events_of_two_names_are_not_joined_and_none_is_lost() {
    let mut w = asking("on saw, heard, came { note json.text(event.at ?? []) }");
    at(&mut w, "saw", "a");
    assert_eq!(at(&mut w, "heard", "b"), ["not rule 0 for 0: Joined"]);
    assert_eq!(at(&mut w, "saw", "c"), ["not rule 0 for 0: Joined"]);
    assert_eq!(at(&mut w, "heard", "d"), ["not rule 0 for 0: Joined"]);
    // One that does not gather is passed over as before.
    assert_eq!(w.event("came", ""), ["not rule 0 for 0: GoesOn"]);
    let next = [
        "run 1 done",
        "run 2 of rule 0 begins",
        "2: note [\"b\", \"d\"]",
    ];
    assert_eq!(done(&mut w, 1), next);
    let next = ["run 2 done", "run 3 of rule 0 begins", "3: note [\"c\"]"];
    assert_eq!(done(&mut w, 2), next);
    assert_eq!(done(&mut w, 3), ["run 3 done"]);
}

#[test]
fn an_event_of_another_name_that_ends_a_run_does_not_take_its_elements() {
    let mut w = asking("on saw, came mode restart { note join(event.at ?? [\"-\"], \" \") }");
    at(&mut w, "saw", "a");
    let next = |run: u64, noted: &str| {
        let before = run - 1;
        let ended = [format!("give up {before}"), format!("run {before} stopped")];
        let begins = [
            format!("run {run} of rule 0 begins"),
            format!("{run}: note {noted}"),
        ];
        [ended, begins].concat()
    };
    assert_eq!(w.event("came", ""), next(2, "-"));
    // What waits is joined to the next of its name, and waits again where another ends that.
    assert_eq!(at(&mut w, "saw", "b"), next(3, "a b"));
    assert_eq!(w.event("came", ""), next(4, "-"));
    assert_eq!(w.event("came", ""), next(5, "-"));
    // It has a run of its own once none goes on.
    let last = ["run 5 done", "run 6 of rule 0 begins", "6: note a b"];
    assert_eq!(done(&mut w, 5), last);
    assert_eq!(done(&mut w, 6), ["run 6 done"]);
}

/// The end of a run and the next event reach the engine together, before the host asks what
/// is to be done.
#[test]
fn an_event_that_comes_with_the_end_of_a_run_is_joined_to_the_one_that_waits() {
    for mode in ["single", "parallel 1", "queue 1", "restart"] {
        let mut w = asking(&format!(
            "on saw mode {mode} {{ defer {{ note \"out\" }}\n  note json.text(event.at) }}"
        ));
        at(&mut w, "saw", "a");
        at(&mut w, "saw", "b");
        let now = w.made.now();
        if mode == "restart" {
            w.rules.call_ended(2, Ok(Value::None), now);
        } else {
            done(&mut w, 1);
            w.rules.call_ended(2, Ok(Value::None), now);
        }
        let last = occurrence("saw", "{at: [\"c\"]}", None);
        w.rules.event(last, now).expect("the event");
        let first = w.says();
        let all = match mode {
            "restart" => "3: note [\"a\", \"b\", \"c\"]",
            // There is a place in the queue for the one that came last.
            "queue 1" => "3: note [\"b\"]",
            _ => "3: note [\"b\", \"c\"]",
        };
        assert_eq!(
            first.last().map(String::as_str),
            Some(all),
            "{mode}: {first:?}"
        );
        done(&mut w, 3);
        let after = done(&mut w, 4);
        let more = if mode == "queue 1" {
            "5: note [\"c\"]"
        } else {
            "run 2 done"
        };
        assert_eq!(
            after.last().map(String::as_str),
            Some(more),
            "{mode}: {after:?}"
        );
    }
}

#[test]
fn a_rule_that_sets_itself_off_is_said_once() {
    let mut w = asking("on saw NOTES");
    at(&mut w, "saw", "a b");
    for call in 1..20 {
        let paths = if call == 8 { "c" } else { "b a" };
        at(&mut w, "saw", paths);
        let said = done(&mut w, call);
        // Run 6 is the fifth in a row that waited for the end of one with the same.
        let is_said = said.iter().any(|line| line.contains("goes round"));
        assert_eq!(is_said, call == 5, "{call}: {said:?}");
    }
}

#[test]
fn more_than_a_list_may_have_is_passed_over_and_said() {
    let mut made = Made::of("on saw { note f\"{len(event.at)}\" }");
    made.place = made
        .place
        .replace("\"units\"", "\"limits\": {\"list\": 5}, \"units\"");
    let mut w = made.starts().expect("the rules");
    at(&mut w, "saw", "a");
    assert_eq!(at(&mut w, "saw", "a b c d"), [""; 0]);
    let said = "rule 0 takes no more than 5";
    assert_eq!(at(&mut w, "saw", "e f g"), [said]);
    // Once for the event that waits.
    assert_eq!(at(&mut w, "saw", "h"), [""; 0]);
    let next = ["run 1 done", "run 2 of rule 0 begins", "2: note 5"];
    assert_eq!(done(&mut w, 1)[..3], next);
    assert_eq!(at(&mut w, "saw", "a b c d"), [""; 0]);
    assert_eq!(at(&mut w, "saw", "e f"), [said]);
}

#[test]
fn an_event_that_lists_too_much_by_itself_is_said_where_another_waits() {
    let mut made = Made::of("on saw { note f\"{len(event.at)}\" }");
    let limits = "\"limits\": {\"list\": 3}, \"units\"";
    made.place = made.place.replace("\"units\"", limits);
    let mut w = made.starts().expect("the rules");
    at(&mut w, "saw", "a");
    assert_eq!(at(&mut w, "saw", "b"), [""; 0]);
    // The three of them that have room are all that wait.
    assert_eq!(
        at(&mut w, "saw", "b c d e"),
        ["rule 0 takes no more than 3"]
    );
}

#[test]
fn the_first_event_that_waits_may_list_too_much_by_itself() {
    for mode in ["single", "restart"] {
        let mut made = Made::of(&format!(
            "on saw mode {mode} {{ note f\"{{len(event.at)}}\" }}"
        ));
        let limits = "\"limits\": {\"list\": 3}, \"units\"";
        made.place = made.place.replace("\"units\"", limits);
        let mut w = made.starts().expect("the rules");
        w.event("saw", "{at: [\"a\"]}");
        let said = "rule 0 takes no more than 3".to_owned();
        let first = at(&mut w, "saw", "b c d e");
        assert_eq!(
            first.iter().filter(|line| **line == said).count(),
            1,
            "{first:?}"
        );
        // What it lists that has room is all there by now.
        let more = at(&mut w, "saw", "b c");
        assert!(!more.contains(&said), "{mode}: {more:?}");
    }
}

#[test]
fn a_run_by_another_event_ends_the_row_of_those_by_the_same() {
    let mut w = asking("on saw, came NOTES");
    at(&mut w, "saw", "a");
    for call in 1..20 {
        if call % 4 == 0 {
            done(&mut w, call);
            w.event("came", "{at: []}");
            continue;
        }
        at(&mut w, "saw", "a");
        let said = done(&mut w, call);
        assert!(
            !said.iter().any(|line| line.contains("goes round")),
            "{said:?}"
        );
    }
}

#[test]
fn a_rule_that_sets_itself_off_is_said_with_each_mode() {
    for mode in ["single", "queue 3", "parallel 2", "restart"] {
        let mut w = asking(&format!("on saw mode {mode} NOTES"));
        at(&mut w, "saw", "a");
        let mut said = Vec::new();
        for run in 1..12 {
            // What the run writes, before it ends.
            let mut all = at(&mut w, "saw", "a");
            all.extend(done(&mut w, run));
            if all.iter().any(|line| line.contains("goes round")) {
                said.push(run);
            }
        }
        // The end of the fifth run, or the event before it, begins the sixth.
        assert_eq!(said, [5], "{mode}");
    }
}

#[test]
fn what_is_saved_often_during_one_run_is_no_circle() {
    for mode in [
        "single",
        "queue 8",
        "queue 2",
        "parallel 8",
        "parallel 3",
        "restart",
    ] {
        let mut w = asking(&format!("on saw mode {mode} NOTES"));
        // The first run takes long, and a person saves the same file meanwhile.
        let mut all = Vec::new();
        for _ in 0..8 {
            all.extend(at(&mut w, "saw", "a"));
        }
        for run in 1..=8 {
            all.extend(done(&mut w, run));
        }
        let circles = all.iter().any(|line| line.contains("goes round"));
        // With `restart` each event ends the run before, and none went on for long.
        assert_eq!(circles, mode == "restart", "{mode}: {all:?}");
    }
}

#[test]
fn runs_by_one_file_after_the_other_are_no_circle() {
    for mode in ["single", "queue 3", "parallel 2", "restart"] {
        let mut w = asking(&format!("on saw mode {mode} NOTES"));
        at(&mut w, "saw", "0");
        let mut all = Vec::new();
        for run in 1..12 {
            all.extend(at(&mut w, "saw", &format!("{run}")));
            all.extend(done(&mut w, run));
        }
        assert!(
            !all.iter().any(|line| line.contains("goes round")),
            "{mode}: {all:?}"
        );
    }
}

#[test]
fn a_run_that_writes_twice_is_a_circle_as_well() {
    for mode in ["single", "queue 3", "parallel 2"] {
        let mut w = asking(&format!("on saw mode {mode} NOTES"));
        at(&mut w, "saw", "a");
        let mut said = 0;
        for run in 1..60 {
            let mut all = at(&mut w, "saw", "a");
            all.extend(at(&mut w, "saw", "a"));
            all.extend(done(&mut w, run));
            said += all
                .iter()
                .filter(|line| line.contains("goes round"))
                .count();
        }
        assert_eq!(said, 1, "{mode}");
    }
}

#[test]
fn what_is_handed_on_did_not_come_while_a_run_went_on() {
    let mut w = asking("on saw, came mode restart NOTES");
    at(&mut w, "saw", "a");
    let mut all = Vec::new();
    for _ in 0..8 {
        // Another event ends the run by `a`, which is begun again behind its own.
        all.extend(at(&mut w, "came", "c"));
        let begun = |line: &&String| line.contains(": note at: c");
        let call = all
            .iter()
            .rfind(begun)
            .and_then(|line| line.split(':').next());
        let call = call.and_then(|call| call.parse().ok());
        all.extend(done(&mut w, call.expect("the call of the run by `came`")));
    }
    let again = all.iter().filter(|line| line.contains(": note at: a"));
    assert_eq!(again.count(), 8, "{all:?}");
    assert!(
        !all.iter().any(|line| line.contains("goes round")),
        "{all:?}"
    );
}

#[test]
fn a_run_that_the_host_stopped_hands_nothing_on() {
    let rules = "on saw, came mode restart { defer { note \"out\" }\n  note json.text(event) }";
    let mut w = asking(rules);
    named(&mut w, "saw", 7, "{at: [\"a\"], n: 7}");
    w.stops(1);
    assert_eq!(
        named(&mut w, "saw", 9, "{at: [\"b\"], n: 9}"),
        Vec::<String>::new()
    );
    assert_eq!(
        named(&mut w, "came", 10, "{n: 10}"),
        ["not rule 0 for 9: Joined"]
    );
    let mut all = Vec::new();
    for call in 2..=6 {
        all.extend(done(&mut w, call));
    }
    let notes: Vec<&String> = all.iter().filter(|line| line.contains("note {")).collect();
    assert_eq!(notes.len(), 2, "{all:?}");
    assert!(notes[0].contains("\"n\": 10"), "{all:?}");
    assert!(notes[1].contains("[\"b\"], \"n\": 9"), "{all:?}");
}

#[test]
fn a_run_that_is_being_ended_hands_on_once() {
    let rules = "on saw, came mode restart { defer { note \"out\" }\n  note json.text(event) }";
    let mut w = asking(rules);
    named(&mut w, "saw", 7, "{at: [\"a\"], n: 7}");
    named(&mut w, "came", 8, "{n: 8}");
    named(&mut w, "saw", 9, "{at: [\"b\"], n: 9}");
    // The run of 7 is in its deferred step still, and 9 is the last that is joined.
    assert_eq!(
        named(&mut w, "came", 10, "{n: 10}"),
        ["not rule 0 for 9: Joined"]
    );
    let mut all = Vec::new();
    for call in 2..=6 {
        all.extend(done(&mut w, call));
    }
    let joined = all
        .iter()
        .filter(|line| line.contains("[\"a\", \"b\"], \"n\": 9"));
    assert_eq!(joined.count(), 1, "{all:?}");
}

#[test]
fn what_comes_next_no_longer_waits_behind_another_name() {
    let rules =
        "on saw, heard, came mode restart { defer { note \"out\" }\n  note json.text(event.at) }";
    let mut w = asking(rules);
    at(&mut w, "saw", "a");
    at(&mut w, "came", "c");
    done(&mut w, 2);
    at(&mut w, "heard", "x");
    at(&mut w, "saw", "b");
    let mut all = Vec::new();
    for call in 4..=12 {
        all.extend(done(&mut w, call));
    }
    let notes = all.iter().filter_map(|line| line.split_once(": note [\""));
    let mut notes: Vec<&str> = notes.map(|(_, rest)| rest).collect();
    notes.sort_unstable();
    assert_eq!(notes, ["a\", \"b\"]", "x\"]"], "{all:?}");
}

#[test]
fn an_event_that_comes_with_the_end_of_runs_has_the_place_that_is_free() {
    // Two runs of three have ended, and what waits takes one of the places.
    let mut w = asking("on saw, came mode parallel 3 NOTES");
    for paths in ["a", "b", "c", "d"] {
        at(&mut w, "saw", paths);
    }
    let now = w.made.now();
    w.rules.call_ended(1, Ok(Value::None), now);
    w.rules.call_ended(2, Ok(Value::None), now);
    let last = occurrence("came", "{at: [\"e\"]}", None);
    w.rules.event(last, now).expect("the event");
    let said = w.says();
    let notes: Vec<&String> = said
        .iter()
        .filter(|line| line.contains("note at"))
        .collect();
    assert_eq!(notes, ["4: note at: d", "5: note at: e"], "{said:?}");

    // The run has ended for which one waited, so there is a place in the queue again.
    let mut w = asking("on came mode queue 1 NOTES");
    at(&mut w, "came", "a");
    at(&mut w, "came", "b");
    let now = w.made.now();
    w.rules.call_ended(1, Ok(Value::None), now);
    let last = occurrence("came", "{at: [\"c\"]}", None);
    w.rules.event(last, now).expect("the event");
    let said = w.says();
    assert!(
        said.contains(&"not rule 0 for none: Waits".to_owned()),
        "{said:?}"
    );
    assert_eq!(
        done(&mut w, 2).last().map(String::as_str),
        Some("3: note at: c")
    );
}

#[test]
fn runs_that_wait_for_none_are_no_circle() {
    let mut w = asking("on saw NOTES");
    for call in 1..20 {
        assert_eq!(at(&mut w, "saw", "a").len(), 2);
        assert_eq!(done(&mut w, call), [format!("run {call} done")]);
    }
}

#[test]
fn an_event_that_is_joined_takes_no_place_of_the_queue() {
    let mut w = asking("on saw, heard, came mode queue 1 NOTES");
    at(&mut w, "saw", "a");
    at(&mut w, "saw", "b");
    at(&mut w, "saw", "c");
    // `b` has begun, and `c` waits past the queue, which has its one place.
    done(&mut w, 1);
    assert_eq!(at(&mut w, "heard", "x"), ["not rule 0 for 0: Waits"]);
    assert_eq!(at(&mut w, "heard", "y"), ["not rule 0 for 0: Joined"]);
    assert_eq!(w.event("came", "{at: []}"), ["not rule 0 for 0: Full(1)"]);
    let mut noted = Vec::new();
    for call in 2..=5 {
        noted.extend(
            done(&mut w, call)
                .into_iter()
                .filter(|line| line.contains("note")),
        );
    }
    assert_eq!(noted, ["3: note at: c", "4: note at: x", "5: note at: y"]);
}

/// The host calls each event by a number, and hears the one of the last whose elements a run
/// has.
#[test]
fn a_run_has_the_name_of_the_last_event_that_was_joined() {
    let mut w = asking("on saw, came mode restart { note \"in\" }");
    let now = w.made.now();
    let mut runs = Vec::new();
    for (name, id) in [("saw", 7), ("came", 8), ("saw", 9), ("came", 10)] {
        let of = occurrence(name, "{at: [\"a\"]}", None);
        w.rules
            .event(of.id(Value::Int(id)), now)
            .expect("the event");
        runs.extend(w.began());
    }
    // What the third was given waits for the end of the last, and is called as that was.
    w.rules.call_ended(4, Ok(Value::None), now);
    runs.extend(w.began());
    let runs: Vec<String> = runs.iter().map(|id| format!("{id:?}")).collect();
    assert_eq!(runs, ["Int(7)", "Int(8)", "Int(9)", "Int(10)", "Int(9)"]);
}

#[test]
fn what_waits_is_let_go_with_the_host() {
    let mut w = asking("on saw NOTES");
    at(&mut w, "saw", "a");
    at(&mut w, "saw", "b");
    assert_eq!(w.end(End::WaitingStand), ["give up 1", "run 1 stopped"]);
    assert!(w.rules.is_over());
}

#[test]
fn a_run_that_goes_on_after_a_new_start_hands_on_what_it_has() {
    for body in [
        "wait 1h\n  note join(event.at, \" \")",
        // The run reads the event no more where it waits.
        "note join(event.at, \" \")\n  wait 1h",
    ] {
        let rules = format!("on saw mode restart {{\n  {body}\n}}");
        let mut w = Made::of(&rules).starts().expect("the rules");
        w.gives("note", Ok(Value::None));
        at(&mut w, "saw", "a b");
        let mut again = w.starts_again(60.0, |_| {}).expect("the state");
        assert_eq!(again.says(), ["run 1 of rule 0 goes on"]);
        let mut said = at(&mut again, "saw", "c");
        said.extend(again.after(3601.0));
        assert_eq!(said[..2], ["run 1 stopped", "run 2 of rule 0 begins"]);
        assert!(said.iter().any(|line| line == "1: note a b c"), "{said:?}");
    }
}

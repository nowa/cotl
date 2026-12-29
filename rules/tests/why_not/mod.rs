//! Why an event did not set off a rule, for a host that asks for it, and what a run that goes
//! on waits for.

use cotl_core::{Duration, Value};
use cotl_rules::{Awaited, Output};

use super::world::{Made, World, occurrence, world};

/// A host that asks why, at a place that keeps nothing.
fn asking(rules: &str) -> World {
    let mut made = Made::of(rules);
    made.says_why_not = true;
    // The states are of no matter here.
    made.place = made.place.replace("\"keeps\": true, ", "");
    made.starts().unwrap_or_else(|why| panic!("{why}\n{rules}"))
}

#[test]
fn a_run_that_goes_on_is_why_by_the_mode() {
    let mut w = asking(
        "on came { wait 9s }\non came mode parallel 2 { wait 9s }\non came mode queue 1 { wait 5s }\non came mode restart { defer { note \"bye\" }\n  wait 9s }",
    );
    assert_eq!(
        w.event("came", ""),
        [
            "run 1 of rule 0 begins",
            "run 2 of rule 1 begins",
            "run 3 of rule 2 begins",
            "run 4 of rule 3 begins",
        ]
    );
    assert_eq!(
        w.event("came", ""),
        [
            "not rule 0 for 0: GoesOn",
            "run 5 of rule 1 begins",
            "not rule 2 for 0: Waits",
            "1: note bye (deferred)",
        ]
    );
    // The first event of `restart` waits still for the end of the run, and loses its place.
    assert_eq!(
        w.event("came", ""),
        [
            "not rule 0 for 0: GoesOn",
            "not rule 1 for 0: Parallel(2)",
            "not rule 2 for 0: Full(1)",
            "not rule 3 for 0: Overtaken",
        ]
    );
    assert_eq!(
        w.ended(1, Ok(Value::None)),
        ["run 4 stopped", "run 6 of rule 3 begins"]
    );
    // An event that waited begins its run, and nothing more is said of it.
    assert_eq!(w.after(5.0), ["run 3 done", "run 7 of rule 2 begins"]);
}

/// What a condition read stands once each, as a file writes its use, with what it was. A kept
/// value that nothing has set is what its `keep` says, and that of a used file is not the
/// condition's own.
#[test]
fn what_the_condition_read_is_told() {
    let mut made = Made::of(
        "use \"other.cotl\" as other\nkeep last = 1 + 2\nkeep seen = \"x\"\non came when level > last and (level > 100 or other.over(level)) and door { note seen }\non came when event.a == 1 and seen == \"y\" { note seen }",
    );
    made.used.insert(
        "other.cotl".to_owned(),
        "keep most = 5\nfn over(x) = x > most".to_owned(),
    );
    made.says_why_not = true;
    let mut w = made.starts().expect("the rules");
    w.is("level", Value::Int(2)).is("door", Value::bool(false));
    assert_eq!(
        w.event("came", "{a: 1}"),
        [
            "not rule 0 for 0: its condition read [level = 2, last = 3] and 0 more",
            "not rule 1 for 0: its condition read [seen = x] and 0 more",
        ]
    );
    w.is("level", Value::Int(7));
    let door =
        "not rule 0 for 0: its condition read [level = 7, last = 3, door = Bool(No)] and 0 more";
    let read = w.event("came", "{a: 2}");
    assert_eq!(read[0], door);
    assert_eq!(
        read[1],
        "not rule 1 for 0: its condition read [] and 0 more"
    );
    // A condition that fails says so to every host, and nothing beside it.
    w.is("level", Value::text("much"));
    let failed = w.event("came", "{a: 2}");
    assert_eq!(failed.len(), 2, "{failed:?}");
    assert!(
        failed[0].starts_with("condition of rule 0 failed: "),
        "{failed:?}"
    );
}

/// One fact that is read again and again stands once, and is counted once.
#[test]
fn what_is_read_often_stands_once() {
    let mut w = asking("on came when any n in range(5000) where level == n + 5000 { note \"x\" }");
    w.is("level", Value::Int(1));
    assert_eq!(
        w.event("came", ""),
        ["not rule 0 for 0: its condition read [level = 1] and 0 more"]
    );
}

/// A host that does not ask is told of none, and of all else the same.
#[test]
fn a_host_that_does_not_ask_is_told_of_none() {
    const RULES: &str = "keep n = 0\non came mode queue 2 when level < 3 { set n += 1\n  ask.name n as name\n  wait 2s }\non came mode restart { wait 3s }\non came mode parallel 2 { wait until door up to 8s }\non may when level > 1 { return deny() }\non came when event.nothing > 1 { note \"x\" }";
    let plays = |says_why_not: bool| {
        let mut made = Made::of(RULES);
        made.says_why_not = says_why_not;
        let mut w = made.starts().expect("the rules");
        w.gives("ask.name", Ok(Value::text("Ada")));
        w.is("door", Value::bool(false));
        let mut said = Vec::new();
        // The same moves for both, dealt by a short row of numbers.
        let mut dealt = 7u64;
        for _ in 0..400 {
            dealt = dealt
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            let turn = dealt >> 33;
            w.is("level", Value::Int((turn / 7 % 5) as i64));
            said.extend(match turn % 7 {
                0..=2 => w.event("came", ""),
                3 => w.event("may", ""),
                4 => {
                    w.is("door", Value::bool(turn.is_multiple_of(2)));
                    w.facts_changed()
                }
                _ => w.after((turn % 4) as f64),
            });
        }
        said
    };
    let (asked, plain) = (plays(true), plays(false));
    let is_why = |line: &&String| line.starts_with("not rule ");
    let more = asked.iter().filter(is_why).count();
    assert!(more > 200, "{more}");
    assert_eq!(plain.iter().filter(is_why).count(), 0);
    let without: Vec<&String> = asked.iter().filter(|line| !is_why(line)).collect();
    assert_eq!(without, plain.iter().collect::<Vec<_>>());
}

#[test]
fn a_run_says_what_it_waits_for() {
    let mut w = world(
        "on came { ask.name \"x\" as name\n  wait 3s\n  wait until door up to 7s }\naction both() { wait 1s }",
    );
    w.is("door", Value::bool(false));
    let seconds = |seconds: i64| Duration(seconds * Duration::SECOND);
    assert_eq!(w.rules.awaited(1), []);
    w.event("came", "");
    assert_eq!(w.rules.awaited(1), [Awaited::Call(1)]);
    w.later(2.0).ended(1, Ok(Value::text("Ada")));
    assert_eq!(w.rules.awaited(1), [Awaited::Time(seconds(5))]);
    w.after(3.0);
    assert_eq!(w.rules.awaited(1), [Awaited::Until(seconds(12))]);
    // The limit stays where it was, however often the value is looked at.
    w.later(2.0).facts_changed();
    assert_eq!(w.rules.awaited(1), [Awaited::Until(seconds(12))]);
    assert_eq!(w.rules.awaited(2), []);
    assert!(w.after(5.0)[0].starts_with("run 1 failed: timeout: "));
    assert_eq!(w.rules.awaited(1), []);
}

/// A state says which of the kept values were set, and what each is.
#[test]
fn a_state_has_the_values_that_were_set() {
    let mut w =
        world("keep a = 1\nkeep b = [1]\nkeep c = none\non came { set a = 2\n  set c = event }");
    let now = w.made.now();
    let came = w.rules.event(occurrence("came", "{x: 5}", None), now);
    came.expect("an event of the place");
    let mut facts = Unset;
    let mut kept = Vec::new();
    while let Some(output) = w.rules.next_output(&mut facts) {
        if let Output::Keep { state, .. } = output {
            let values = state.values().iter();
            kept = values
                .map(|(name, value)| (name.as_str().to_owned(), value.written()))
                .collect();
        }
    }
    let kept: Vec<(&str, &str)> = kept
        .iter()
        .map(|(name, value)| (&**name, &**value))
        .collect();
    assert_eq!(kept, [("a", "2"), ("c", "{x: 5}")]);
}

/// A host whose rules read no fact.
struct Unset;

impl cotl_core::Facts for Unset {
    fn fact(&mut self, name: &str, _: &[Value]) -> cotl_core::Fallible<Value> {
        panic!("the rules read no fact, and here `{name}`")
    }
}

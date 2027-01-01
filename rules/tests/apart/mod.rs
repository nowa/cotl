//! Uses of a call with `parallel` that the host does apart from their run (RFC 0017, "Uses
//! apart"): what the rules say of them, and how they end with their run.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use cotl_core::{
    Act, Facts, Failure, FailureCode, Fallible, Files, Needs, Reply, Sent, SentFailure, UseError,
    Used, Value, load,
};
use cotl_rules::{Awaited, End};

use crate::world::{Made, World};

/// Rules at a place that lets four uses go on at a time, with a host that does as many apart.
fn apart(rules: &str) -> World {
    let mut made = Made::of(rules);
    made.place = made
        .place
        .replace("\"calls\"", "\"parallel\": 4, \"calls\"");
    made.apart = 4;
    made.starts().unwrap_or_else(|why| panic!("{why}\n{rules}"))
}

struct NoFiles;

impl Files for NoFiles {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Err(UseError::new(format!("no file `{path}`")))
    }
}

/// What another thread of the host has for a use: it does every action at once, and writes
/// down what it did.
#[derive(Default)]
struct Hand(Vec<String>);

impl Facts for Hand {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        panic!("no fact `{name}`")
    }

    fn act(&mut self, act: &Act<'_>) -> Option<Fallible<Value>> {
        let args = act.args();
        let said = args.iter().map(|(_, value)| match value {
            Value::Text(text) => text.as_str(),
            other => panic!("only texts are noted: {other:?}"),
        });
        let said: Vec<&str> = said.collect();
        self.0.push(format!("{} {}", act.action(), said.join(" ")));
        Some(Ok(Value::None))
    }
}

impl World {
    /// Does a use that the rules asked for, from its first step or, with `ends`, as one that
    /// its host ends before that. Gives what its actions did, and what the rules say then.
    fn does_use(&mut self, number: u64, ends: bool) -> (Vec<String>, Vec<String>) {
        let of = self.uses.remove(&number).expect("a use that was asked for");
        let (name, text) = &self.made.files[0];
        let loaded = load(name, text, &self.made.host(), &mut NoFiles).expect("the file");
        let mut run = loaded.start_apart(of).expect("the action of the use");
        let (mut hand, zone) = (Hand::default(), self.zone.clone());
        let needs = if ends {
            run.end(&mut hand, &*zone)
        } else {
            run.go(None, &mut hand, &*zone)
        };
        let how = match needs {
            Needs::Done(_) if run.has_stopped() => Reply::Stopped,
            Needs::Done(value) => Reply::Gave(Sent::of(&value).into_value()),
            Needs::Failed(failure) => Reply::Failed(SentFailure::of(&failure).into_failure()),
            Needs::Stopped => Reply::Ended,
            other => panic!("the use came to {other:?}"),
        };
        (hand.0, self.use_ended(number, how))
    }

    fn use_ended(&mut self, number: u64, how: Reply) -> Vec<String> {
        let now = self.made.now();
        self.rules.use_ended(number, how, now);
        self.says()
    }
}

const SUMS: &str = "on came {\n  defer { note \"over\" }\n  \
     sum n each n in event.ns parallel 2 as sums\n  note json.text(sums)\n}\n\n\
     action sum(n: int) {\n  note f\"{n}\"\n  return n * 10\n}";

#[test]
fn uses_are_asked_for_up_to_the_most_and_give_their_values() {
    let mut w = apart(SUMS);
    let said = w.event("came", "{ns: [1, 2, 3]}");
    assert_eq!(
        said,
        [
            "run 1 of rule 0 begins",
            "1: use for run 1",
            "2: use for run 1"
        ]
    );
    let awaited: Vec<_> = w.rules.awaits().collect();
    assert_eq!(awaited, [(1, Awaited::Use(1)), (1, Awaited::Use(2))]);
    // The second ends first, and the third begins for it.
    let (did, said) = w.does_use(2, false);
    assert_eq!(did, ["note 2"]);
    assert_eq!(said, ["3: use for run 1"]);
    assert_eq!(w.does_use(3, false).1, [""; 0]);
    assert_eq!(w.does_use(1, false).1, ["4: note [10, 20, 30]"]);
    assert_eq!(w.ended(4, Ok(Value::None)), ["5: note over (deferred)"]);
    assert_eq!(w.ended(5, Ok(Value::None)), ["run 1 done"]);
    // A number that no run waits for is passed over.
    assert_eq!(w.use_ended(1, Reply::Ended), [""; 0]);
}

#[test]
fn a_host_that_does_none_apart_has_them_in_turns() {
    let mut made = Made::of(SUMS);
    made.place = made
        .place
        .replace("\"calls\"", "\"parallel\": 4, \"calls\"");
    let mut w = made.starts().expect("the rules");
    w.gives("note", Ok(Value::None));
    assert_eq!(
        w.event("came", "{ns: [1, 2]}"),
        [
            "run 1 of rule 0 begins",
            "1: note 1",
            "2: note 2",
            "3: note [10, 20]",
            "4: note over (deferred)",
            "run 1 done",
        ]
    );
}

#[test]
fn a_run_and_its_uses_have_the_units_and_the_calls_of_the_place_together() {
    let with = |calls: &str| {
        let mut made = Made::of(SUMS);
        let limits = format!("\"parallel\": 4, \"calls\": {calls}");
        made.place = made.place.replace("\"calls\": 1000", &limits);
        made.apart = 4;
        let mut w = made.starts().expect("the rules");
        let mut said = w.event("came", "{ns: [1, 2, 3]}");
        for number in [1, 2, 3] {
            said.extend(w.does_use(number, false).1);
        }
        said
    };
    // Three of the uses and one of the run.
    assert!(with("4").contains(&"4: note [10, 20, 30]".to_owned()));
    let said = with("2");
    let failed = said
        .iter()
        .find(|line| line.starts_with("run 1 failed: limit"));
    assert!(failed.is_some() || said.last().is_some_and(|line| line.contains("(deferred)")));
    assert!(
        !said.iter().any(|line| line.contains("note [10")),
        "{said:?}"
    );
}

#[test]
fn a_run_that_a_restart_ends_waits_for_the_end_of_its_uses() {
    let rules = SUMS.replacen("on came {", "on came mode restart {", 1);
    let mut w = apart(&rules);
    w.event("came", "{ns: [1, 2, 3]}");
    // Each use is ended once, and the next run waits for the end of this one.
    assert_eq!(
        w.event("came", "{ns: [4]}"),
        ["end use 1", "end use 2"],
        "the host is told to end the uses"
    );
    assert_eq!(w.does_use(1, true), (vec![], vec![]));
    assert_eq!(
        w.does_use(2, true).1,
        ["3: note over (deferred)"],
        "the deferred steps of the run begin behind the end of its uses"
    );
    let said = w.ended(3, Ok(Value::None));
    assert_eq!(
        said,
        [
            "run 1 stopped",
            "run 2 of rule 0 begins",
            "4: use for run 2"
        ]
    );
}

#[test]
fn a_use_that_was_done_before_it_heard_of_the_end_is_taken() {
    let mut w = apart(SUMS);
    w.event("came", "{ns: [1, 2, 3]}");
    assert_eq!(w.end(End::All), ["end use 1", "end use 2"]);
    assert!(w.rules.leaves_runs() && !w.rules.is_over());
    // No other use begins, whatever this one gives.
    assert_eq!(w.does_use(2, false).1, [""; 0]);
    let failure = Failure::new(FailureCode::Failed, "too late");
    assert_eq!(
        w.use_ended(1, Reply::Failed(failure)).last(),
        Some(&"3: note over (deferred)".to_owned())
    );
    w.ended(3, Ok(Value::None));
    assert!(w.rules.is_over());
}

#[test]
fn a_host_that_ends_at_once_waits_for_no_use() {
    let mut w = apart(SUMS);
    w.event("came", "{ns: [1, 2, 3]}");
    assert_eq!(
        w.end(End::AtOnce),
        ["give up 1", "give up 2", "run 1 stopped"]
    );
    assert!(w.rules.is_over());
    assert_eq!(w.use_ended(1, Reply::Ended), [""; 0]);
}

#[test]
fn a_use_that_stops_ends_its_run_behind_the_uses_beside_it() {
    let rules = "on came {\n  one n each n in [1, 2, 3] parallel 3\n  note \"never\"\n}\n\n\
         action one(n: int) {\n  if n == 2 { stop }\n}";
    let mut w = apart(rules);
    assert_eq!(w.event("came", "").len(), 4);
    let (_, said) = w.does_use(2, false);
    let mut said = said;
    for number in [1, 3] {
        said.extend(w.does_use(number, false).1);
    }
    // Those that have begun go on to their end.
    assert_eq!(said, ["run 1 done"]);
}

#[test]
fn a_run_that_finds_the_word_of_the_host_waits_for_its_uses() {
    let word = Arc::new(AtomicBool::new(false));
    let mut made = Made::of(SUMS);
    made.place = made
        .place
        .replace("\"calls\"", "\"parallel\": 4, \"calls\"");
    made.apart = 4;
    made.stop = Some(word.clone().into());
    let mut w = made.starts().expect("the rules");
    w.event("came", "{ns: [1, 2, 3]}");
    word.store(true, Ordering::Relaxed);
    // The run finds it when it goes on, and begins no third use. What the use beside this one
    // does is for the host to end.
    assert_eq!(w.does_use(1, false).1, [""; 0]);
    assert_eq!(w.does_use(2, false).1, ["3: note over (deferred)"]);
    assert!(!word.load(Ordering::Relaxed), "the run puts the word back");
    assert_eq!(w.ended(3, Ok(Value::None)), ["run 1 stopped"]);
}

#[test]
fn a_host_that_set_its_word_and_then_ends_the_run_ends_its_uses() {
    let word = Arc::new(AtomicBool::new(false));
    let mut made = Made::of(SUMS);
    made.place = made
        .place
        .replace("\"calls\"", "\"parallel\": 4, \"calls\"");
    made.apart = 4;
    made.stop = Some(word.clone().into());
    let mut w = made.starts().expect("the rules");
    w.event("came", "{ns: [1, 2, 3]}");
    word.store(true, Ordering::Relaxed);
    assert_eq!(w.does_use(1, false).1, [""; 0]);
    // The word is put back before the run is told: found once more, it ends its deferred steps.
    word.store(false, Ordering::Relaxed);
    assert_eq!(w.stops(1), ["end use 2"]);
    assert_eq!(w.does_use(2, true).1, ["3: note over (deferred)"]);
    assert_eq!(w.ended(3, Ok(Value::None)), ["run 1 stopped"]);
}

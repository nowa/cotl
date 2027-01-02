use super::*;
use crate::rules::{
    cotl_now, cotl_rules, cotl_rules_answer, cotl_rules_cancel, cotl_rules_changed, cotl_rules_end,
    cotl_rules_event, cotl_rules_free, cotl_rules_list, cotl_rules_new, cotl_rules_next,
    cotl_rules_not_kept, cotl_rules_over, cotl_rules_start, cotl_rules_stop, cotl_rules_time,
    cotl_rules_wake,
};
use crate::stop::{cotl_stop, cotl_stop_free, cotl_stop_set};
use crate::value::{cotl_drop, owned};

const EVENTS: &str = r#"{"pack": "table", "version": 1, "events": [
  {"name": "played", "fields": {"type": "object", "properties": {"card": {"type": "string"}}}},
  {"name": "key", "asked_for": {"type": "string"}, "fields": {"type": "object"}},
  {"name": "may", "fields": {"type": "object"},
   "answers": [{"name": "deny", "main": "why",
     "params": {"type": "object", "properties": {"why": {"type": "string"}}}}, {"name": "allow"}],
   "combine": ["deny", "allow"]}
]}"#;

const TABLE: &str = r#"{"place": "table", "level": 2, "packs": ["game", "table", "clock"], "keeps": true,
  "units": 1000000, "calls": 1000, "parallel": 4}"#;

/// Microseconds from the start, and 1 May 2026 at 08:00 in UTC with them.
fn now(passed_us: i64) -> cotl_now {
    cotl_now::of(passed_us, 1_777_622_400_000_000 + passed_us)
}

/// Rules with their host, which are freed with this.
struct Ruling {
    host: *mut cotl_host,
    rules: *mut cotl_rules,
    game: Box<Game>,
}

impl Drop for Ruling {
    fn drop(&mut self) {
        // SAFETY: both were made below, and nothing uses them any more.
        unsafe {
            assert_eq!(cotl_rules_free(self.rules), is::DONE);
            assert_eq!(cotl_host_free(self.host), is::DONE);
        }
    }
}

fn json(text: &str) -> Value {
    cotl_core::read_value(text).expect("a value of the language")
}

/// Rules of one file, with its state where one was kept.
fn ruled(source: &str, state: Option<Value>) -> ((c_int, Value), Ruling) {
    stopped_by(source, state, null())
}

/// The same with a word that stops its runs.
fn stopped_by(
    source: &str,
    state: Option<Value>,
    stop: *const cotl_stop,
) -> ((c_int, Value), Ruling) {
    let host = host_at(TABLE, &[PACK, EVENTS, ::cotl_rules::CLOCK], &FUNCTIONS);
    let mut file = Record::default();
    file.set("name".into(), Value::text("house.cotl"));
    file.set("text".into(), Value::text(source));
    if let Some(state) = state {
        file.set("state".into(), state);
    }
    let mut files = owned(Value::list(vec![Value::Record(file)]));
    let (mut rules, at) = (null_mut(), now(0));
    // SAFETY: what is given stands for as long as the call goes on.
    let gave = unsafe {
        let gave = of(|out| {
            let files = &raw const files;
            cotl_rules_new(
                host,
                files,
                None,
                null_mut(),
                stop,
                &raw const at,
                &raw mut rules,
                out,
            )
        });
        cotl_drop(&raw mut files);
        gave
    };
    let game = Box::default();
    (gave, Ruling { host, rules, game })
}

#[track_caller]
fn rules(source: &str) -> Ruling {
    let (gave, ruling) = ruled(source, None);
    done(gave);
    ruling
}

impl Ruling {
    /// Gives one value to a function.
    fn with(value: Value, give: impl FnOnce(*const cotl_value) -> c_int) -> c_int {
        let mut value = owned(value);
        let gave = give(&raw const value);
        // SAFETY: the value was made here.
        unsafe { cotl_drop(&raw mut value) };
        gave
    }

    fn event(&self, event: &str, at: i64) -> (c_int, Value) {
        let at = now(at);
        // SAFETY: as above.
        of(|out| unsafe {
            Self::with(json(event), |event| {
                cotl_rules_event(self.rules, event, &raw const at, out)
            })
        })
    }

    fn next(&mut self) -> (c_int, Value) {
        let user = std::ptr::from_mut(&mut *self.game).cast();
        // SAFETY: as above.
        of(|out| unsafe { cotl_rules_next(self.rules, user, out) })
    }

    /// Everything that is to be done, as it is written. A state is said by its name alone, and
    /// what the functions did stands among it.
    fn rest(&mut self) -> Vec<String> {
        let mut all = Vec::new();
        loop {
            let (number, said) = self.next();
            all.append(&mut self.game.said);
            match number {
                is::NOTHING => return all,
                is::DONE => {}
                _ => panic!("{number}: {}", shown(&said)),
            }
            let Value::Record(said) = said else {
                panic!("no record")
            };
            all.push(match said.get_str("state") {
                Some(_) => "keep".to_owned(),
                None => shown(&Value::Record(said)),
            });
        }
    }

    fn answer(&self, number: u64, reply: c_int, value: Value, at: i64) -> c_int {
        let at = now(at);
        // SAFETY: as above.
        Self::with(value, |value| unsafe {
            cotl_rules_answer(self.rules, number, reply, value, &raw const at)
        })
    }

    fn wake(&self) -> Option<i64> {
        let mut at = 0;
        // SAFETY: as above.
        let is = unsafe { cotl_rules_wake(self.rules, &raw mut at) };
        (is == 1).then_some(at)
    }
}

#[test]
fn a_rule_does_its_actions_at_once() {
    let mut w = rules("on played {\n  hp.add 3 as now\n  show f\"{event.card} {now} {hp}\"\n}\n");
    assert_eq!(
        shown(&done(w.event(
            r#"{name: "played", fields: {card: "ace"}, id: 7}"#,
            0
        ))),
        "false"
    );
    assert_eq!(
        w.rest(),
        [
            r#"{kind: "began", run: 1, rule: 1, event: 7}"#,
            "hp.add 3, why none 0",
            "show \"ace 3 3\"",
            r#"{kind: "ended", run: 1, rule: 1, how: "done"}"#,
        ]
    );
}

#[test]
fn what_the_rules_are_is_listed() {
    let w = rules("on key \"ctrl+s\" { show \"s\" }\non played, clock.tick 2s { show \"p\" }\n");
    // SAFETY: as above.
    let all = done(of(|out| unsafe { cotl_rules_list(w.rules, out) }));
    assert_eq!(
        shown(&all),
        r#"[{number: 1, file: "house.cotl", line: 1, head: "on key \"ctrl+s\"", events: [{name: "key", asked: "ctrl+s"}]}, {number: 2, file: "house.cotl", line: 2, head: "on played, clock.tick 2s", events: [{name: "played"}, {name: "clock.tick", asked: 2s}]}]"#
    );
}

/// An action that is done later comes as a call, and what it gives goes on in the rule.
#[test]
fn a_call_that_is_done_later_is_asked_for() {
    let mut w = rules("on played {\n  slow 4 as got\n  show got\n}\n");
    done(w.event(r#"{name: "played"}"#, 0));
    assert_eq!(
        w.rest(),
        [
            r#"{kind: "began", run: 1, rule: 1}"#,
            r#"{kind: "call", call: 1, run: 1, do: "slow", with: {n: 4}, file: "house.cotl", line: 2}"#,
        ]
    );
    assert_eq!(w.answer(2, is::GAVE, Value::None, 1), is::MISUSE);
    assert_eq!(w.answer(1, is::ENDED, Value::None, 1), is::MISUSE);
    assert_eq!(w.answer(1, is::GAVE, Value::text("four"), 1), is::DONE);
    assert_eq!(
        w.rest(),
        [
            "show \"four\"",
            r#"{kind: "ended", run: 1, rule: 1, how: "done"}"#
        ]
    );
    // It was answered, and what comes after that is passed over, whatever it is.
    assert_eq!(w.answer(1, is::GAVE, Value::None, 2), is::DONE);
    assert_eq!(w.answer(1, is::ENDED, Value::None, 2), is::DONE);
    assert!(w.rest().is_empty());
}

/// What a rule set is the host's before the action behind it is done, and the action is done
/// by its function.
#[test]
fn a_state_comes_before_the_action_behind_it() {
    let source = "keep n = 0\non played {\n  set n += 1\n  show n\n}\n";
    let mut w = rules(source);
    done(w.event(r#"{name: "played"}"#, 0));
    let began = w.next();
    assert_eq!(shown(&done(began)), r#"{kind: "began", run: 1, rule: 1}"#);
    let Value::Record(keep) = done(w.next()) else {
        panic!("no record")
    };
    assert_eq!(keep.get_str("kind").map(shown).as_deref(), Some("\"keep\""));
    assert_eq!(
        keep.get_str("file").map(shown).as_deref(),
        Some("\"house.cotl\"")
    );
    assert!(w.game.said.is_empty());
    assert_eq!(
        w.rest(),
        ["show 1", r#"{kind: "ended", run: 1, rule: 1, how: "done"}"#]
    );
    // A host that starts with the state goes on from it.
    let state = keep.get_str("state").expect("a state").clone();
    let (gave, mut again) = ruled(source, Some(state));
    done(gave);
    done(again.event(r#"{name: "played"}"#, 0));
    assert!(again.rest().contains(&"show 2".to_owned()));
    let (gave, _) = ruled(source, Some(Value::bytes(b"no state".to_vec())));
    assert_eq!(gave.0, is::FAILED);
    assert!(shown(&gave.1).contains("bad_input"), "{}", shown(&gave.1));
}

/// No action is done behind what could not be kept, which is given once more with the next
/// thing that the host tells.
#[test]
fn an_action_behind_a_state_that_was_not_kept_is_refused() {
    let mut w = rules(
        "keep n = 0\non played {\n  set n += 1\n  show n else { slow (if failed.code == \"refused\" then 7 else 0) }\n}\n",
    );
    done(w.event(r#"{name: "played"}"#, 0));
    done(w.next());
    assert!(shown(&done(w.next())).contains("keep"));
    let (name, len) = c("house.cotl");
    // SAFETY: as above.
    assert_eq!(unsafe { cotl_rules_not_kept(w.rules, name, len) }, is::DONE);
    assert_eq!(
        w.rest(),
        [
            r#"{kind: "call", call: 2, run: 1, do: "slow", with: {n: 7}, file: "house.cotl", line: 4}"#,
        ]
    );
    assert_eq!(w.answer(2, is::GAVE, Value::None, 1), is::DONE);
    let rest = w.rest();
    assert!(rest.contains(&"keep".to_owned()), "{rest:?}");
}

#[test]
fn an_event_that_is_awaited_is_answered() {
    let mut w = rules(
        "on may {\n  if event.n > 3 { return deny(\"too many\") }\n  return allow()\n}\non may {\n  slow 1\n  return allow()\n}\n",
    );
    let asked = w.event(
        r#"{name: "may", fields: {n: 4}, id: "a", awaited: true}"#,
        0,
    );
    assert_eq!(shown(&done(asked)), "true");
    let all = w.rest();
    assert!(
        all.contains(
            &r#"{kind: "answer", event: "a", name: "may", answer: "deny", with: {why: "too many"}}"#
                .to_owned()
        ),
        "{all:?}"
    );
    done(w.event(
        r#"{name: "may", fields: {n: 1}, id: "b", awaited: true, rules: [2]}"#,
        0,
    ));
    w.rest();
    let (mut was, at) = (7, now(1));
    for waited in [1, 0] {
        // SAFETY: as above.
        let gave = Ruling::with(Value::text("b"), |id| unsafe {
            cotl_rules_cancel(w.rules, id, &raw const at, &raw mut was)
        });
        assert_eq!((gave, was), (is::DONE, waited));
    }
    let all = w.rest();
    assert!(
        all.iter().any(|said| said.contains("give_up"))
            && all.iter().any(|said| said.contains("stopped")),
        "{all:?}"
    );
}

/// An event need not have a name of its own, and the answer to one without says none.
#[test]
fn an_answer_has_no_field_for_what_its_event_lacks() {
    let mut w = rules("on may => allow()\n");
    let asked = w.event(r#"{name: "may", fields: {n: 4}, awaited: true}"#, 0);
    assert_eq!(shown(&done(asked)), "true");
    let all = w.rest();
    let answer = all.iter().find(|said| said.contains(r#"kind: "answer""#));
    assert!(
        answer.is_some_and(|answer| !answer.contains("event")),
        "{all:?}"
    );
}

#[test]
fn time_and_changed_facts_take_a_run_on() {
    let mut w = rules("on played {\n  wait until hp > 2 up to 1h\n  wait 5s\n  show \"on\"\n}\n");
    done(w.event(r#"{name: "played"}"#, 0));
    w.rest();
    w.game.hp = 3;
    let at = now(1_000_000);
    // SAFETY: as above.
    let told = unsafe { cotl_rules_changed(w.rules, &raw const at) };
    assert_eq!(told, is::DONE);
    assert!(!w.rest().contains(&"show \"on\"".to_owned()));
    assert_eq!(w.wake(), Some(6_000_000));
    let at = now(6_000_000);
    // SAFETY: as above.
    assert_eq!(unsafe { cotl_rules_time(w.rules, &raw const at) }, is::DONE);
    assert!(w.rest().contains(&"show \"on\"".to_owned()));
    assert_eq!(w.wake(), None);
}

#[test]
fn a_host_starts_and_stops_a_run() {
    let mut w =
        rules("action work(n: int) {\n  defer { show \"tidy\" }\n  slow n\n  return n\n}\n");
    let start = |start: &str| {
        let (mut run, at) = (0_u64, now(0));
        // SAFETY: as above.
        let gave = of(|out| unsafe {
            Ruling::with(json(start), |start| {
                cotl_rules_start(w.rules, start, &raw const at, &raw mut run, out)
            })
        });
        (gave, run)
    };
    let (gave, run) = start(r#"{file: "house.cotl", action: "work", args: {n: 2}, id: "w"}"#);
    done(gave);
    assert!(misuse(start(r#"{file: "house.cotl", action: "wrok"}"#).0).contains("wrok"));
    misuse(start(r#"{action: "work"}"#).0);
    assert_eq!(
        w.rest(),
        [
            r#"{kind: "began", run: 1, rule: 1, id: "w"}"#,
            r#"{kind: "call", call: 1, run: 1, do: "slow", with: {n: 2}, file: "house.cotl", line: 3}"#,
        ]
    );
    let at = now(1);
    // SAFETY: as above.
    let told = unsafe { cotl_rules_stop(w.rules, run, &raw const at) };
    assert_eq!(told, is::DONE);
    assert_eq!(
        w.rest(),
        [
            r#"{kind: "give_up", call: 1}"#,
            "show \"tidy\"",
            r#"{kind: "ended", run: 1, rule: 1, how: "stopped"}"#,
        ]
    );
}

#[test]
fn the_end_of_the_rules_is_waited_for() {
    let mut w = rules("on played {\n  defer { slow 1 }\n  wait 1h\n}\n");
    done(w.event(r#"{name: "played"}"#, 0));
    w.rest();
    let at = now(1);
    // SAFETY: as above.
    unsafe {
        assert_eq!(cotl_rules_over(w.rules), 0);
        assert_eq!(cotl_rules_end(w.rules, 0, &raw const at), is::DONE);
        let all = w.rest();
        assert!(
            all.iter().any(|said| said.contains("deferred: true")),
            "{all:?}"
        );
        assert_eq!(cotl_rules_over(w.rules), 0);
        assert_eq!(w.answer(1, is::GAVE, Value::None, 2), is::DONE);
        w.rest();
        assert_eq!(cotl_rules_over(w.rules), 1);
    }
}

/// A program that ends may leave the runs that wait to the next one, by the state that it kept.
#[test]
fn a_run_that_waits_is_left_to_the_next_host() {
    let source = "on played {\n  wait 5s\n  show \"late\"\n}\n";
    let mut w = rules(source);
    done(w.event(r#"{name: "played"}"#, 0));
    let mut state = None;
    let mut all = Vec::new();
    let mut next = |w: &mut Ruling| {
        while let (is::DONE, Value::Record(said)) = w.next() {
            state = said.get_str("state").cloned().or(state.take());
            all.push(shown(said.get_str("how").unwrap_or(&Value::None)));
        }
    };
    next(&mut w);
    let at = now(1);
    // SAFETY: as above.
    let ended = unsafe { cotl_rules_end(w.rules, 1, &raw const at) };
    assert_eq!(ended, is::DONE);
    next(&mut w);
    assert!(all.contains(&"\"stands\"".to_owned()), "{all:?}");

    let (gave, mut w) = ruled(source, state);
    done(gave);
    w.rest();
    let at = now(6_000_000);
    // SAFETY: as above.
    assert_eq!(unsafe { cotl_rules_time(w.rules, &raw const at) }, is::DONE);
    let all = w.rest();
    assert!(all.contains(&"show \"late\"".to_owned()), "{all:?}");
}

#[test]
fn what_is_wrong_with_the_rules_is_told() {
    let (gave, _) = ruled("on playd { show 1 }\n", None);
    assert_eq!(gave.0, is::FINDINGS);
    assert!(shown(&gave.1).contains("playd"), "{}", shown(&gave.1));
    let w = rules("on played { hp.add 101 }\n");
    assert!(misuse(w.event(r#"{name: "playd"}"#, 0)).contains("playd"));
    assert_eq!(
        misuse(w.event(r#"{name: "played", rules: [2]}"#, 0)),
        "`rules` are numbers that `cotl_rules_list` gives"
    );
    misuse(w.event("[1]", 0));
    let (name, len) = c("no.cotl");
    // SAFETY: as above.
    unsafe {
        assert_eq!(cotl_rules_not_kept(w.rules, name, len), is::MISUSE);
        assert_eq!(cotl_rules_over(null()), 0);
        assert_eq!(cotl_rules_free(null_mut()), is::DONE);
        assert_eq!(cotl_rules_time(w.rules, null()), is::MISUSE);
    }
}

/// A failure of a rule is told with its step, and one of a condition with its rule.
#[test]
fn a_failure_in_a_rule_is_told() {
    let mut w = rules("on played { hp.add 101 }\non played when 1 / event.n > 0 { show 1 }\n");
    done(w.event(r#"{name: "played", fields: {n: 0}}"#, 0));
    let all = w.rest();
    assert!(
        all.iter().any(|said| said.contains(
            r#"how: "failed", failure: {code: "too_much", message: "at most 100 at a time", by: "host", file: "house.cotl", line: 1, final: true}"#
        )),
        "{all:?}"
    );
    assert!(
        all.iter().any(|said| said.starts_with(r#"{kind: "condition_failed", rule: 2, failure: {code: "#)),
        "{all:?}"
    );
}

/// What a function of the host is not to do is refused, and ends nothing.
#[test]
fn rules_are_not_used_from_their_own_function() {
    unsafe extern "C" fn uses_them(
        call: *const cotl_call,
        _: *const cotl_value,
        _: usize,
        _: *mut cotl_value,
    ) -> c_int {
        // SAFETY: the test gives the rules as `user`.
        unsafe {
            let rules = *call.cast::<*mut cotl_rules>();
            let at = now(1);
            assert_eq!(cotl_rules_time(rules, &raw const at), is::MISUSE);
            assert_eq!(cotl_rules_free(rules), is::MISUSE);
            let rule = crate::host::cotl_call_rule(call);
            let run = crate::host::cotl_call_run(call);
            assert_eq!((rule, run), (1, 1));
        }
        is::DONE
    }
    let mut functions = FUNCTIONS.to_vec();
    functions[5] = ("show", uses_them);
    let host = host_at(TABLE, &[PACK, EVENTS, ::cotl_rules::CLOCK], &functions);
    let files = json(r#"[{name: "a.cotl", text: "on played { show 1 }"}]"#);
    let (mut rules, at) = (null_mut(), now(0));
    // SAFETY: as above.
    unsafe {
        done(of(|out| {
            Ruling::with(files, |files| {
                let (rules, at) = (&raw mut rules, &raw const at);
                cotl_rules_new(host, files, None, null_mut(), null(), at, rules, out)
            })
        }));
        done(of(|out| {
            Ruling::with(json(r#"{name: "played"}"#), |event| {
                cotl_rules_event(rules, event, &raw const at, out)
            })
        }));
        let mut kinds = 0;
        while of(|out| cotl_rules_next(rules, rules.cast(), out)).0 == is::DONE {
            kinds += 1;
        }
        assert_eq!(kinds, 2);
        assert_eq!(cotl_host_free(host), is::MISUSE);
        assert_eq!(cotl_rules_free(rules), is::DONE);
        assert_eq!(cotl_host_free(host), is::DONE);
    }
}

/// A word that was set while no run went on ends the next one, which puts it back. The condition
/// of a rule does not look at it: no run would come that puts it back.
#[test]
fn a_word_ends_the_next_run_and_is_put_back() {
    let stop = super::inside::word();
    let source = "on played when hp == 0 {\n  hp.add 0\n  show \"on\"\n}\n";
    let (gave, mut w) = stopped_by(source, None, stop);
    done(gave);
    // SAFETY: the word is there.
    unsafe { cotl_stop_set(stop) };
    done(w.event(r#"{name: "played"}"#, 0));
    let all = w.rest();
    assert!(
        all.iter().any(|said| said.contains(r#"how: "stopped""#)) && w.game.hp == 0,
        "{all:?}"
    );
    done(w.event(r#"{name: "played"}"#, 1));
    let all = w.rest();
    assert!(all.contains(&"show \"on\"".to_owned()), "{all:?}");
    // SAFETY: as above.
    unsafe { cotl_stop_free(stop) };
}

/// A host in Rust may have calls that outlast it, and its state says which. Here such a run is
/// let go, and where it is ended before, nothing of the call is said to the program.
#[test]
fn a_run_at_a_call_that_outlasted_another_host_is_let_go() {
    use ::cotl_rules::{Asker, Now, Occurrence, Output, RuleFacts, Rules, Setup, Source};
    use cotl_core::{Act, Fallible, Host, Pack, Place};

    struct Outlasts;
    impl RuleFacts for Outlasts {
        fn fact(&mut self, _: Asker, _: &str, _: &[Value]) -> Fallible<Value> {
            Ok(Value::Int(0))
        }
        fn act(&mut self, _: Asker, _: &Act<'_>) -> Option<Fallible<Value>> {
            None
        }
        fn outlasts(&mut self, _: Asker, _: &str, _: &Record) -> bool {
            true
        }
    }
    let source = "on played {\n  slow 1 else { show failed.code }\n}\n";
    let packs = [PACK, EVENTS, ::cotl_rules::CLOCK].map(|pack| Pack::from_json(pack).unwrap());
    let host = Host::new(Place::from_json(TABLE).unwrap(), packs.to_vec()).unwrap();
    let now = Now {
        passed: cotl_core::Duration(0),
        wall: cotl_core::Time::at(0).unwrap(),
    };
    let mut files = crate::file::OfProgram::new(None, null_mut());
    let mut states = |_: &str| Ok(None);
    let zone = cotl_core::Ahead(0);
    let setup = Setup::new(host, zone, &mut files, &mut states);
    let files = [Source {
        name: "house.cotl",
        text: source,
    }];
    let mut rules = Rules::new(&files, setup, now).unwrap();
    rules
        .event(Occurrence::new("played", Record::default()), now)
        .unwrap();
    let mut state = None;
    while let Some(output) = rules.next_output(&mut Outlasts) {
        if let Output::Keep { state: of, .. } = output {
            state = Some(Value::bytes(of.bytes()));
        }
    }
    let state = state.expect("the run is kept at its call");

    let (gave, mut w) = ruled(source, Some(state.clone()));
    done(gave);
    let all = w.rest();
    assert!(all[0].starts_with(r#"{kind: "let_go", "#), "{all:?}");

    // Where the rules end and leave their runs, this one is left as it was.
    let (gave, mut w) = ruled(source, Some(state.clone()));
    done(gave);
    let at = super::rules::now(1);
    // SAFETY: as above.
    let ends = unsafe { cotl_rules_end(w.rules, 1, &raw const at) };
    assert_eq!(ends, is::DONE);
    let all = w.rest();
    assert!(
        all.iter().any(|said| said.contains(r#"how: "stands""#)),
        "{all:?}"
    );
    assert!(!all.iter().any(|said| said.contains("call")), "{all:?}");

    let (gave, mut w) = ruled(source, Some(state));
    done(gave);
    // SAFETY: as above.
    let ends = unsafe { cotl_rules_end(w.rules, 0, &raw const at) };
    assert_eq!(ends, is::DONE);
    let all = w.rest();
    assert!(all.iter().any(|said| said.contains("ended")), "{all:?}");
    assert!(!all.iter().any(|said| said.contains("give_up")), "{all:?}");
}

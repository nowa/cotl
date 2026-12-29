//! A host that takes what version 0.1.1 added, beside the one of `host_0_1_0.rs`.
//!
//! **Once 0.1.1 is out, nobody changes this file while versions begin with 0.1.** A version
//! that does not build it, or with which it says something else, is not compatible with
//! 0.1.1: the version is to be mended, or it is 0.2.0. What a later version adds has a host
//! of its own.

use cotl_core::{
    Ahead, Duration, Facts, Failure, FailureCode, Fallible, Files, Host, Needs, Pack, Place,
    Record, Reply, Time, UnreadField, UseError, Used, Value,
};
use cotl_rules::{
    Awaited, Ended, NotStarted, Now, Occurrence, Output, Rules, Setup, Source, Start, WhyNot,
};

const PACK: &str = r#"{"pack": "desk", "version": 1, "actions": [
  {"name": "desk.note", "main": "text", "effect": ["writes"], "params": {
    "type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}],
  "events": [{"name": "desk.bell", "fields": {"type": "object",
    "properties": {"loud": {"type": "boolean"}}, "required": ["loud"]}}]}"#;
const PLACE: &str = r#"{"place": "desk", "level": 2, "packs": ["desk"], "keeps": true, "units": 100000, "calls": 100}"#;
const TEXT: &str = "# Waits for someone.
action tell_when(who, after: duration) {
  defer { desk.note f\"over for {who}\" }
  wait after
  return f\"{who} may go\"
}
";

struct Nothing;

impl Facts for Nothing {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        let message = format!("there is no fact `{name}`");
        Err(Failure::new(FailureCode::NotThere, message))
    }
}

impl Files for Nothing {
    fn used(&mut self, _: &str, _: &str) -> Result<Used, UseError> {
        Err(UseError::new("this host has no other files"))
    }
}

fn now(seconds: i64) -> Now {
    Now {
        passed: Duration(seconds * Duration::SECOND),
        wall: Time::at((1_000_000 + seconds) * Duration::SECOND).expect("a moment"),
    }
}

fn rules(text: &str, kept: Option<&[u8]>) -> Rules {
    let place = Place::from_json(PLACE).expect("the place");
    let pack = Pack::from_json(PACK).expect("the pack");
    let name = "wait-1.cotl";
    let mut files = Nothing;
    let mut states = |_: &str| Ok(kept.map(<[u8]>::to_vec));
    let setup = Setup::new(
        Host::new(place, vec![pack]).expect("the host"),
        Ahead(0),
        &mut files,
        &mut states,
    )
    .says_why_not(true);
    Rules::new(&[Source { name, text }], setup, now(0)).expect("a file without an error")
}

fn shown(value: &Value) -> String {
    match value {
        Value::None => "none".to_owned(),
        value => value.shown(&Ahead(0)).expect("a value with a text"),
    }
}

/// What the rules say, as lines. Each call is done at once. The last state is put into `kept`.
fn says(rules: &mut Rules, at: Now, kept: &mut Vec<u8>) -> Vec<String> {
    let mut said = Vec::new();
    while let Some(output) = rules.next_output(&mut Nothing) {
        match output {
            Output::Keep { state, .. } => *kept = state.bytes(),
            Output::Call { number, args, .. } => {
                said.push(format!(
                    "note {}",
                    shown(args.get_str("text").expect("a text"))
                ));
                rules.call_ended(number, Ok(Value::None), at);
            }
            Output::Began {
                rule, goes_on, id, ..
            } => {
                let of = &rules.rules()[rule];
                let action = of.action.as_deref().expect("an action");
                said.push(format!(
                    "{action} on line {} for {}{}",
                    of.head.line,
                    shown(&id),
                    if goes_on { " goes on" } else { "" }
                ));
            }
            Output::Ended { how, gave, .. } => said.push(match how {
                Ended::Done => format!("done: {}", shown(&gave)),
                Ended::Stopped => format!("stopped: {}", shown(&gave)),
                Ended::Failed(failure) => format!("failed: {}", failure.code.as_str()),
                _ => "another end".to_owned(),
            }),
            Output::LetGo { id, .. } => said.push(format!("let go for {}", shown(&id))),
            _ => {}
        }
    }
    said
}

fn start(who: &str, seconds: i64) -> Start {
    let mut args = Record::default();
    args.set("who".into(), Value::text(who));
    let after = Duration(seconds * Duration::SECOND);
    args.set("after".into(), Value::Duration(after));
    Start::new("wait-1.cotl", "tell_when", args).id(Value::text(who))
}

#[test]
fn a_host_starts_an_action_stops_a_run_and_knows_the_others_again() {
    let mut kept = Vec::new();
    let mut first = rules(TEXT, None);
    for (who, seconds) in [("Ada", 60), ("Bob", 90), ("Cy", 120)] {
        first.start(start(who, seconds), now(0)).expect("a run");
    }
    let run = first.start(start("Di", 60), now(0)).expect("a run");
    first.stop(run, now(0));
    assert_eq!(
        says(&mut first, now(0), &mut kept),
        [
            "tell_when on line 2 for Ada",
            "tell_when on line 2 for Bob",
            "tell_when on line 2 for Cy",
            "tell_when on line 2 for Di",
            "stopped: none"
        ]
    );
    first.time_passed(now(60));
    let over = ["note over for Ada", "done: Ada may go"];
    assert_eq!(says(&mut first, now(60), &mut kept), over);

    // Another host goes on with the other two.
    let mut second = rules(TEXT, Some(&kept));
    let on = [
        "tell_when on line 2 for Bob goes on",
        "tell_when on line 2 for Cy goes on",
    ];
    assert_eq!(says(&mut second, now(0), &mut kept), on);
    second.stop(1, now(0));
    let stopped = ["note over for Bob", "stopped: none"];
    assert_eq!(says(&mut second, now(0), &mut kept), stopped);

    // A text that has changed goes on with none of them, and the host knows whom to tell.
    let mut third = rules(&TEXT.replace("may go", "goes"), Some(&kept));
    assert_eq!(says(&mut third, now(0), &mut kept), ["let go for Cy"]);
}

#[test]
fn what_is_not_started_is_told() {
    let mut rules = rules(TEXT, None);
    let args = Record::default;
    let why = rules.start(Start::new("other.cotl", "tell_when", args()), now(0));
    assert_eq!(why, Err(NotStarted::NoFile("other.cotl".to_owned())));
    let why = rules.start(Start::new("wait-1.cotl", "other", args()), now(0));
    assert!(matches!(why, Err(NotStarted::NoAction { action, .. }) if action == "other"));
    // Arguments that do not fit fail the run.
    let run = Start::new("wait-1.cotl", "tell_when", args());
    rules.start(run, now(0)).expect("a run");
    let said = says(&mut rules, now(0), &mut Vec::new());
    assert_eq!(
        said,
        ["tell_when on line 2 for none", "failed: bad_arguments"]
    );
    rules.end(cotl_rules::End::All, now(0));
    assert_eq!(rules.start(start("Ada", 1), now(0)), Err(NotStarted::Ends));
}

/// A host that shows a person what their rules make of an event.
#[test]
fn a_host_is_told_why_nothing_began_and_what_a_run_waits_for() {
    let text = "keep rung = 0
on desk.bell when event.loud {
  set rung += 1
  wait 1m
}
on desk.bell mode queue 1 { wait 1h }
on desk.bell mode parallel 1 { wait until rung > 5 up to 2h }
";
    let mut rules = rules(text, None);
    let mut kept = None;
    let mut said = Vec::new();
    for (at, loud) in [(1, true), (2, true), (3, false)] {
        let mut fields = Record::default();
        fields.set("loud".into(), Value::bool(loud));
        let event = Occurrence::new("desk.bell", fields).id(Value::Int(at));
        assert_eq!(rules.event(event, now(at)), Ok(false));
        while let Some(output) = rules.next_output(&mut Nothing) {
            match output {
                Output::Keep { state, .. } => kept = Some(state),
                Output::NotSetOff {
                    rule, event, why, ..
                } => said.push(format!(
                    "{} not by {}: {}",
                    rules.rules()[rule].head.line,
                    shown(&event),
                    match why {
                        WhyNot::Condition { read, more, .. } => format!("read {read:?} and {more}"),
                        WhyNot::GoesOn => "one goes on".to_owned(),
                        WhyNot::Parallel(most) => format!("{most} go on"),
                        WhyNot::Waits => "waits".to_owned(),
                        WhyNot::Full(most) => format!("{most} waits"),
                        _ => "another reason".to_owned(),
                    }
                )),
                _ => {}
            }
        }
    }
    assert_eq!(
        said,
        [
            "2 not by 2: one goes on",
            "6 not by 2: waits",
            "7 not by 2: 1 go on",
            "2 not by 3: read [] and 0",
            "6 not by 3: 1 waits",
            "7 not by 3: 1 go on"
        ]
    );
    let state = kept.expect("a state");
    let values: Vec<(&str, String)> = state
        .values()
        .iter()
        .map(|(name, value)| (name.as_str(), shown(value)))
        .collect();
    assert_eq!(values, [("rung", "1".to_owned())]);
    let waits = |run| match &rules.awaited(run)[..] {
        [Awaited::Time(at)] => format!("time {}", at.0 / Duration::SECOND),
        [Awaited::Until(at)] => format!("value {}", at.0 / Duration::SECOND),
        other => format!("{other:?}"),
    };
    let all = [waits(1), waits(2), waits(3), waits(9)];
    assert_eq!(all, ["time 61", "time 3601", "value 7201", "[]"]);
}

#[test]
fn a_host_is_told_which_fields_of_a_pack_are_not_read() {
    let text = r#"{"pack": "p", "facts": [{"name": "p.f", "gives": {}, "colour": 1}]}"#;
    let pack = Pack::from_json(text).expect("the pack is read");
    let unread: Vec<UnreadField> = pack.not_read();
    let said: Vec<_> = unread
        .iter()
        .map(|field| {
            (
                field.at.as_str(),
                field.field.as_str(),
                field.near,
                field.of,
            )
        })
        .collect();
    assert_eq!(
        said,
        [
            ("facts[0].gives", "gives", Some("type"), "fact"),
            ("facts[0].colour", "colour", None, "fact"),
        ]
    );
}

/// Counts up to a number, and has all but the first two at hand.
struct Counts {
    left: i64,
    needs: usize,
}

impl Counts {
    fn next(&mut self) -> Reply {
        self.left -= 1;
        if self.left < 0 {
            Reply::Ended
        } else {
            Reply::Gave(Value::Int(self.left))
        }
    }
}

impl Facts for Counts {
    fn fact(&mut self, name: &str, args: &[Value]) -> Fallible<Value> {
        Nothing.fact(name, args)
    }

    fn next_element(&mut self, stream: u32) -> Option<Reply> {
        assert_eq!(stream, 0, "the only stream of the run");
        (self.needs > 1).then(|| self.next())
    }
}

#[test]
fn a_host_gives_the_elements_that_it_has_at_hand() {
    let pack = r#"{"pack": "n", "facts": [{"name": "n.down", "stream": true, "effect": ["reads"],
        "params": {"type": "object", "properties": {"from": {"type": "integer"}},
                   "required": ["from"]}, "gives": {"type": "integer"}}]}"#;
    let place = r#"{"place": "n", "level": 3, "packs": ["n"], "units": 10000}"#;
    let pack = Pack::from_json(pack).expect("the pack");
    let host = Host::new(Place::from_json(place).expect("the place"), vec![pack]);
    let text = "action main() {\n  let sum = 0\n  for n in n.down(100) { set sum += n }\n  \
                return sum\n}\n";
    let loaded = cotl_core::load("n.cotl", text, &host.expect("the host"), &mut Nothing);
    let mut counts = Counts {
        left: 100,
        needs: 0,
    };
    let loaded = loaded.expect("the file is read");
    let mut run = loaded.start("main", Record::default()).expect("an action");
    let mut needs = run.go(None, &mut counts, &Ahead(0));
    while let Needs::Next { id, .. } = needs {
        counts.needs += 1;
        let reply = counts.next();
        needs = run.go(Some((id, reply)), &mut counts, &Ahead(0));
    }
    assert!(matches!(needs, Needs::Done(Value::Int(4950))), "{needs:?}");
    assert_eq!(counts.needs, 2);
}

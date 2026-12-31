//! A host that is written for version 0.1.0 of cotl, with a program of cotl, its rules and
//! what it shows of both.
//!
//! **While versions begin with 0.1, nobody changes this file, its pack or `build.rs`.** A
//! version that does not build it, or with which it says something else, is not compatible
//! with 0.1.0: the version is to be mended, or it is 0.2.0. What a later version adds has a
//! host of its own beside this one.
//!
//! Versions that begin with 0.2 build it as well, with what 0.2.0 asks of a host changed in
//! it and marked there: no more than that is asked.
//!
//! It takes only what the documentation shows and nothing of `cotl_core::tools`. An enum that
//! may grow has an arm for the rest, and one that may not is matched without: were it to grow,
//! this file would build no more, which is what the promise says of it.

use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use cotl_core::{
    Ahead, By, Code, Duration, Facts, Failure, FailureCode, Fallible, Files, Finding, Host, Kind,
    Level, Limits, Loaded, Mode, Nearest, Needs, Pack, ParamType, Place, Record, Reply, Run, Sent,
    SentFailure, Since, SourceKind, Step, StopWord, Taker, Time, UnfitHead, UseApart, UseError,
    Used, Value, Waiting, Why, Zone, changes, check, check_file, is_word, laid_out, load,
    load_with, read_literal, read_text, read_value, said,
};
use cotl_rules::{
    Asker, End, Ended, NoEvent, NotRead, Now, Occurrence, Output, RuleFacts, Rules, Setup, Source,
    Stored,
};
use cotl_std::Standard;

include!(concat!(env!("OUT_DIR"), "/ready.rs"));

const PACK: &str = include_str!("../packs/desk_0_1_0.json");
const PLACE: &str =
    r#"{"place": "desk", "level": 3, "packs": ["desk"], "units": 100000, "calls": 100}"#;

const LIB: &str = "fn shout(t) = upper(t) + \"!\"\n";

const TEXT: &str = r#"use "lib.cotl" as lib

let greeting = "good morning"

# Opens the apps of the morning.
action main(app: text, size: int = 2) {
  desk.open app size=size as window
  wait 2s
  wait until desk.ready up to 10s else { desk.note "not ready" }
  for line in desk.log { desk.note lib.shout(line) }
  add n each n in [1, 2] parallel 2 as sums
  desk.open "nothing" else { desk.note failed.code }
  return {id: window.id, sums: sums}
}

action add(n: int) {
  desk.note f"add {n}"
  return n + 1
}

action spin() { while true { } }

example lib.shout("a") gives "A!"
"#;

const RULES: &str = r#"
keep seen = 0

on desk.came when event.who != "nobody" and not desk.ready {
  set seen += 1
  wait 5s
  desk.note f"{event.who} is number {seen}"
}

on desk.may => if event.what == "leave" then deny("not yet") else allow()
"#;

fn host() -> Host {
    let place = Place::from_json(PLACE).expect("the place");
    let pack = Pack::from_json(PACK).expect("the pack");
    assert_eq!((pack.name(), pack.version()), ("desk", 1));
    assert!(pack.not_held().is_empty());
    Host::new(place, vec![pack]).expect("the host")
}

struct Shelf;

impl Files for Shelf {
    fn used(&mut self, from: &str, path: &str) -> Result<Used, UseError> {
        match path {
            "lib.cotl" => Ok(Used {
                name: "lib.cotl".to_owned(),
                text: LIB.to_owned(),
            }),
            _ => Err(UseError::new(format!(
                "{from} uses {path}, and there is none"
            ))),
        }
    }
}

/// The desk: its facts, its log and what it says of all that was done.
#[derive(Default)]
struct Desk {
    said: Vec<String>,
    log: BTreeMap<u32, Vec<&'static str>>,
    is_ready: bool,
}

impl Facts for Desk {
    fn fact(&mut self, name: &str, args: &[Value]) -> Fallible<Value> {
        assert!(args.is_empty());
        match name {
            "desk.ready" => Ok(Value::bool(self.is_ready)),
            _ => Err(Failure::new(
                FailureCode::NotThere,
                format!("no fact `{name}`"),
            )),
        }
    }
}

/// The desk for its rules, which says what each of them asks.
struct ForRules<'a>(&'a mut Desk);

impl RuleFacts for ForRules<'_> {
    fn fact(&mut self, by: Asker, name: &str, args: &[Value]) -> Fallible<Value> {
        let gave = Facts::fact(self.0, name, args);
        self.0.said.push(format!("rule {} asks {name}", by.rule));
        gave
    }
}

impl Desk {
    fn does(&mut self, action: &str, args: &Record) -> Fallible<Value> {
        let text = |name: &str| match args.get_str(name) {
            Some(Value::Text(text)) => text.as_str().to_owned(),
            _ => String::new(),
        };
        match action {
            "desk.open" if text("app") == "nothing" => Err(Failure::new(
                FailureCode::named("no_app"),
                "there is no such app",
            )),
            "desk.open" => {
                let size = args.get_str("size").and_then(as_int).unwrap_or(1);
                self.said.push(format!("open {} {size}", text("app")));
                let mut window = Record::default();
                window.set("id".into(), Value::Int(7));
                Ok(Value::Record(window))
            }
            "desk.note" => {
                self.said.push(format!("note {}", text("text")));
                Ok(Value::None)
            }
            _ => Err(Failure::new(
                FailureCode::Refused,
                format!("no action `{action}`"),
            )),
        }
    }
}

fn as_int(value: &Value) -> Option<i64> {
    match value {
        Value::Int(int) => Some(*int),
        Value::None
        | Value::Bool(_)
        | Value::Num(_)
        | Value::Duration(_)
        | Value::Time(_)
        | Value::Text(_)
        // Of 0.2.0: what a host that looks at every kind of value has to add for it.
        | Value::Bytes(_)
        | Value::List(_)
        | Value::Record(_) => None,
    }
}

fn reply(gave: Fallible<Value>) -> Reply {
    match gave {
        Ok(value) => Reply::Gave(value),
        Err(failure) => Reply::Failed(failure),
    }
}

/// Does a run to its end, and each use that it hands out in a run of its own.
fn runs(loaded: &Loaded, mut run: Run, desk: &mut Desk) -> Result<Value, Box<Failure>> {
    let zone: &dyn Zone = &Ahead(0);
    let mut apart: Vec<(u32, UseApart)> = Vec::new();
    let mut needs = run.go(None, desk, zone);
    loop {
        let answer = match needs {
            Needs::Call {
                id,
                action,
                args,
                at,
                ..
            } => {
                assert!(at.line > 0);
                Some((id, reply(desk.does(&action, &args))))
            }
            Needs::Wait { id, time, .. } => {
                desk.said
                    .push(format!("wait {}", time.0 / Duration::SECOND));
                Some((id, Reply::Go))
            }
            Needs::Until { id, limit, .. } => {
                desk.said
                    .push(format!("until {}", limit.0 / Duration::SECOND));
                Some((
                    id,
                    if desk.is_ready {
                        Reply::Go
                    } else {
                        Reply::AtLimit
                    },
                ))
            }
            Needs::Next {
                id, stream, opens, ..
            } => {
                if let Some((fact, args)) = opens {
                    assert!(fact == "desk.log" && args.is_empty());
                    desk.log.insert(stream, vec!["two", "one"]);
                }
                let line = desk.log.get_mut(&stream).and_then(Vec::pop);
                Some((
                    id,
                    line.map_or(Reply::Ended, |line| Reply::Gave(Value::text(line))),
                ))
            }
            Needs::Close { id, stream, .. } => {
                desk.log.remove(&stream);
                Some((id, Reply::Go))
            }
            Needs::Use { id, of, .. } => {
                // As bytes, as another process has it.
                let mut bytes = Vec::new();
                of.write(&mut bytes);
                apart.push((id, UseApart::read(&mut &bytes[..]).expect("the same use")));
                None
            }
            Needs::Answers => {
                let (id, of) = apart.remove(0);
                let own = loaded.start_apart(of).expect("a use of this file");
                Some((id, apart_and_back(runs(loaded, own, desk))))
            }
            Needs::Done(value) => return Ok(value),
            Needs::Failed(failure) => return Err(failure),
            Needs::Stopped => return Ok(Value::text("stopped")),
        };
        needs = run.go(answer, desk, zone);
    }
}

/// What a use gave, sent as bytes and read again.
fn apart_and_back(gave: Fallible<Value>) -> Reply {
    let mut bytes = Vec::new();
    match gave {
        Ok(value) => {
            Sent::of(&value).write(&mut bytes);
            Reply::Gave(Sent::read(&mut &bytes[..]).expect("a value").into_value())
        }
        Err(failure) => {
            SentFailure::of(&failure).write(&mut bytes);
            let read = SentFailure::read(&mut &bytes[..]).expect("a failure");
            Reply::Failed(read.into_failure())
        }
    }
}

fn arguments(app: &str) -> Record {
    let mut args = Record::default();
    args.set("app".into(), Value::text(app));
    args
}

fn json(value: &Value) -> String {
    value.to_json(&Ahead(0), Limits::default()).expect("JSON")
}

#[test]
fn a_file_is_checked_and_shown() {
    let host = host();
    assert!(check_file("day.cotl", TEXT, &host, &mut Shelf).is_empty());
    assert!(read_text(TEXT).is_empty());
    assert_eq!(laid_out("let  a=1\n").expect("laid out"), "let a = 1\n");
    assert!(said(TEXT).is_none());

    let wrong = "action main() {\n  desk.opne \"mail\"\n}\n";
    let found: Vec<Finding> = check(wrong, &host);
    let [finding] = &found[..] else {
        panic!("one finding: {found:?}")
    };
    assert!(finding.is_error() && finding.code == Code::NoAction);
    assert_eq!((finding.start.line, finding.start.column), (2, 3));
    assert_eq!(finding.nearest[0], "desk.open");
    assert_eq!(
        &wrong[finding.bytes.0 as usize..finding.bytes.1 as usize],
        "desk.opne"
    );
    match finding.level {
        Level::Error => {}
        _ => panic!("an error"),
    }
    assert!(finding.to_json("day.cotl").starts_with('{'));

    let wrong = "let first = split(\"a=b\", \"=\", max=1)[0]\n";
    let fixed = check(wrong, &host)[0].fixed(wrong).expect("a fix");
    assert!(check(&fixed, &host).is_empty(), "{fixed}");
}

#[test]
fn what_a_file_may_do_is_listed_and_compared() {
    let host = host();
    let loaded = load("day.cotl", TEXT, &host, &mut Shelf).expect("no error");
    assert!(loaded.warnings().is_empty());
    let uses = loaded.effects(&host).expect("a list");
    let open = uses
        .iter()
        .find(|of| of.name == "desk.open")
        .expect("a use");
    assert_eq!(open.effect.as_deref(), Some(&["starts".to_owned()][..]));
    assert_eq!(host.use_of(open), "desk.open … size=…");
    // Nothing of its two arguments is written, so no shape says a part of one.
    assert!(open.shapes().is_empty());

    let listed = loaded.listed(&host, "day.cotl").expect("a list");
    let main = listed
        .iter()
        .find(|of| &*of.within == "main")
        .expect("main");
    let app = &main.uses[0].args[0];
    assert_eq!((&*app.name, app.from.len()), ("app", 1));
    match app.from[0].kind {
        SourceKind::Argument => assert_eq!(app.from[0].name, "app"),
        _ => panic!("it comes from an argument: {app:?}"),
    }

    let other = TEXT.replace("desk.open \"nothing\"", "desk.open \"mail\"");
    let other = load("day.cotl", &other, &host, &mut Shelf).expect("no error");
    let now = other.listed(&host, "day.cotl").expect("a list");
    assert!(changes(&listed, &listed).is_empty());
    let changed = changes(&listed, &now);
    let since: Vec<&str> = changed.uses.iter().map(|of| of.since.as_str()).collect();
    assert!(
        !changed.is_empty() && since.contains(&Since::Added.as_str()),
        "{since:?}"
    );

    let heads: Vec<_> = loaded.heads().collect();
    let head = heads.iter().find(|head| head.name == "main").expect("main");
    assert_eq!(head.description, ["Opens the apps of the morning."]);
    assert_eq!(
        (&*head.params[0].name, &head.params[0].kind),
        ("app", &ParamType::Text)
    );
    assert_eq!(head.params[1].default.as_deref(), Some("2"));
}

#[test]
fn a_run_asks_and_the_host_does() {
    let host = host();
    let loaded = load("day.cotl", TEXT, &host, &mut Shelf).expect("no error");
    let mut desk = Desk::default();
    let greeting = loaded
        .compute("greeting", &mut desk, &Ahead(0))
        .expect("a `let`");
    assert_eq!(
        json(&greeting.value.expect("its value")),
        r#""good morning""#
    );

    let mut run = loaded.start("main", arguments("mail")).expect("main");
    run.apart(2);
    let gave = runs(&loaded, run, &mut desk).expect("done");
    assert_eq!(json(&gave), r#"{"id": 7, "sums": [2, 3]}"#);
    assert_eq!(
        desk.said,
        [
            "open mail 2",
            "wait 2",
            "until 10",
            "note not ready",
            "note ONE!",
            "note TWO!",
            "note add 1",
            "note add 2",
            "note no_app",
        ]
    );

    let run = loaded.start("main", Record::default()).expect("main");
    let failure = runs(&loaded, run, &mut desk).expect_err("it has no app");
    assert_eq!(
        (failure.code.as_str(), failure.by),
        ("bad_arguments", By::Language)
    );
    let about = failure.about.as_deref().expect("what it is about");
    assert_eq!(
        (about.name(), about.why()),
        (Some("app"), Some(Why::Missing))
    );
    let known = |step: &Step| matches!(step, Step::Field(_) | Step::Element);
    assert!(about.path().iter().all(known));
}

#[test]
fn a_run_that_waits_goes_on_after_the_host_is_started_again() {
    let host = host();
    let loaded = load("day.cotl", TEXT, &host, &mut Shelf).expect("no error");
    let mut desk = Desk::default();
    let mut run = loaded.start("main", arguments("notes")).expect("main");
    let Needs::Call {
        id, action, args, ..
    } = run.go(None, &mut desk, &Ahead(0))
    else {
        panic!("a call")
    };
    let answer = (id, reply(desk.does(&action, &args)));
    assert!(matches!(
        run.go(Some(answer), &mut desk, &Ahead(0)),
        Needs::Wait { .. }
    ));

    let written = json(&Value::Record(run.written().expect("it waits")));
    let read = Record::from_json(&written, Limits::default()).expect("a record");
    let mut again = loaded.resume(&read).expect("the same run");
    let id = match again.waits().expect("it waits") {
        Waiting::Time { id, .. } | Waiting::Until { id, .. } => id,
        Waiting::Call { action, .. } => panic!("it waits for `{action}`"),
    };
    let needs = again.go(Some((id, Reply::Go)), &mut desk, &Ahead(0));
    assert!(matches!(needs, Needs::Until { .. }), "{needs:?}");
    // The host ends it: a run that waits ends at once.
    assert!(matches!(again.end(&mut desk, &Ahead(0)), Needs::Stopped));
}

/// A host whose calls outlast it keeps the run with the call, begins the call, and is
/// started again before the answer comes.
#[test]
fn a_run_that_waits_for_an_answer_goes_on_after_the_host_is_started_again() {
    let host = host();
    let loaded = load("day.cotl", TEXT, &host, &mut Shelf).expect("no error");
    let mut desk = Desk::default();
    let mut run = loaded.start("main", arguments("notes")).expect("main");
    let Needs::Call { action, args, .. } = run.go(None, &mut desk, &Ahead(0)) else {
        panic!("a call")
    };
    let written = json(&Value::Record(run.written().expect("one call alone")));
    let gave = reply(desk.does(&action, &args));
    let calls = run.calls();
    drop(run);

    let read = Record::from_json(&written, Limits::default()).expect("a record");
    let mut again = loaded.resume(&read).expect("the same run");
    let Some(Waiting::Call {
        id,
        action: asked,
        args: with,
        at,
        ..
    }) = again.waits()
    else {
        panic!("it waits for the answer")
    };
    assert_eq!(
        (asked, &*at.file, again.calls()),
        (action, "day.cotl", calls)
    );
    assert_eq!(json(&Value::Record(with)), json(&Value::Record(args)));
    // It is not asked for anew, and goes on with the answer.
    assert!(matches!(
        again.go(None, &mut desk, &Ahead(0)),
        Needs::Answers
    ));
    assert!(matches!(
        again.go(Some((id, gave)), &mut desk, &Ahead(0)),
        Needs::Wait { .. }
    ));
}

#[test]
fn a_run_ends_at_the_word_of_its_host() {
    static WORD: AtomicBool = AtomicBool::new(true);
    // Enough units for a look at the word. A run that finds none ends by them.
    let place = PLACE.replace("100000", "8000000");
    let place = Place::from_json(&place).expect("the place");
    let host = Host::new(place, vec![Pack::from_json(PACK).expect("the pack")]).expect("the host");
    let loaded = load("day.cotl", TEXT, &host, &mut Shelf).expect("no error");
    let own = Arc::new(AtomicBool::new(true));
    let words: [StopWord; 2] = [(&WORD).into(), own.clone().into()];
    for word in words {
        let mut run = loaded.start("spin", Record::default()).expect("spin");
        run.stop_at(word);
        let failure = runs(&loaded, run, &mut Desk::default()).expect_err("it is ended");
        assert_eq!(failure.code, FailureCode::Limit);
    }
    assert!(!WORD.load(Ordering::Relaxed) && !own.load(Ordering::Relaxed));
}

#[test]
fn an_action_that_a_host_cannot_begin_is_a_finding() {
    let most = std::hint::black_box(3);
    let host = host().with_head_rule(move |heads| {
        let is_long = |name: &str| name.len() > most;
        let params = heads.iter().enumerate().flat_map(|(action, head)| {
            let params = head.params.iter().enumerate();
            params.map(move |(param, of)| (action, param, of))
        });
        params
            .filter(|(_, _, of)| is_long(&of.name))
            .map(|(action, param, _)| {
                UnfitHead::new(action, param, "the name is long", "a short name")
            })
            .collect()
    });
    let found = check("action main(short: text) { }", &host);
    assert_eq!(found[0].code, Code::UnfitHead);
    assert_eq!(found[0].message, "the name is long");
}

fn now(seconds: i64) -> Now {
    Now {
        passed: Duration(seconds * Duration::SECOND),
        wall: Time::at(seconds * Duration::SECOND).expect("a moment"),
    }
}

/// The rules of the desk, with what was kept of them.
fn rules(kept: Option<Vec<u8>>, text: &str) -> Result<Rules, NotRead> {
    let place = Place::from_json(PLACE).expect("the place").keeping();
    assert!(place.keeps());
    let pack = Pack::from_json(PACK).expect("the pack");
    let host = Host::new(place, vec![pack, cotl_rules::clock()]).expect("the host");
    let mut states = |_: &str| -> Stored { Ok(kept.clone()) };
    let word = Arc::new(AtomicBool::new(false));
    let mut shelf = Shelf;
    let setup = Setup::new(host, Rc::new(Ahead(0)), &mut shelf, &mut states)
        .look_every(Duration(Duration::SECOND))
        .stop_at(word)
        .worked_out(false);
    Rules::new(
        &[Source {
            name: "rules.cotl",
            text,
        }],
        setup,
        now(0),
    )
}

/// Does what the rules say, and gives the last state that was to be kept.
fn says(rules: &mut Rules, desk: &mut Desk, at: Now) -> Option<Vec<u8>> {
    let mut kept = None;
    while let Some(output) = rules.next_output(&mut ForRules(desk)) {
        match output {
            Output::Keep { file, state, .. } => {
                assert_eq!(&*file, "rules.cotl");
                kept = Some(state.bytes());
            }
            Output::Call {
                number,
                action,
                args,
                ..
            } => {
                let gave = desk.does(&action, &args);
                rules.call_ended(number, gave, at);
            }
            Output::Began { rule, .. } => desk.said.push(format!("began {rule}")),
            Output::Ended { how, .. } => desk.said.push(match how {
                Ended::Done => "done".to_owned(),
                Ended::Stopped => "stopped".to_owned(),
                Ended::Failed(failure) => format!("failed {}", failure.message),
                _ => "ended".to_owned(),
            }),
            Output::Answer { event, answer, .. } => {
                let answer = answer.map_or(Value::None, Value::Record);
                desk.said
                    .push(format!("answer {} {}", json(&event), json(&answer)));
            }
            other => panic!("the desk has no such rules: {other:?}"),
        }
    }
    kept
}

fn came(name: &str, field: &str, value: &str) -> Occurrence {
    let mut fields = Record::default();
    fields.set(field.into(), Value::text(value));
    Occurrence::new(name, fields)
}

#[test]
fn rules_are_set_off_and_outlast_a_restart() {
    let mut desk = Desk::default();
    let mut first = rules(None, RULES).expect("the rules");
    assert_eq!(first.rules().len(), 2);
    let head = &first.rules()[0].head;
    assert!(head.conditional && head.events[0].event == "desk.came");
    match head.mode {
        Mode::Single | Mode::Restart | Mode::Queue(_) | Mode::Parallel(_) => {}
    }

    assert_eq!(
        first.event(came("desk.came", "who", "nobody"), now(1)),
        Ok(false)
    );
    assert_eq!(
        first.event(came("desk.came", "who", "Ada"), now(1)),
        Ok(false)
    );
    let kept = says(&mut first, &mut desk, now(1)).expect("a state");
    assert_eq!(first.wake_at(), Some(Duration(6 * Duration::SECOND)));
    let none = first.event(came("desk.gone", "who", "Ada"), now(1));
    assert_eq!(none, Err(NoEvent("desk.gone".to_owned())));
    let asked = came("desk.may", "what", "leave")
        .id(Value::Int(4))
        .awaited(true)
        .for_rules(vec![1]);
    assert_eq!(first.event(asked, now(2)), Ok(true));
    says(&mut first, &mut desk, now(2));
    first.end(End::WaitingStand, now(3));
    says(&mut first, &mut desk, now(3));

    let mut second = rules(Some(kept), RULES).expect("the rules again");
    assert!(second.wake_at().is_some());
    second.time_passed(now(10));
    says(&mut second, &mut desk, now(10));
    second.end(End::All, now(11));
    says(&mut second, &mut desk, now(11));
    assert!(second.is_over());
    assert_eq!(
        desk.said,
        [
            "rule 0 asks desk.ready",
            "began 0",
            "began 1",
            "done",
            r#"answer 4 {"answer": "deny", "why": "not yet"}"#,
            "ended",
            "began 0",
            "note Ada is number 1",
            "done",
        ]
    );
}

/// The desk for rules whose windows are open longer than the program goes on.
struct Outlasting<'a>(&'a mut Desk);

impl RuleFacts for Outlasting<'_> {
    fn fact(&mut self, _: Asker, name: &str, args: &[Value]) -> Fallible<Value> {
        Facts::fact(self.0, name, args)
    }

    fn outlasts(&mut self, by: Asker, action: &str, _: &Record) -> bool {
        assert!(by.run.is_some());
        action == "desk.open"
    }
}

/// The host begins a call under its ticket, is started again, and finds the answer by it.
#[test]
fn a_call_of_a_rule_that_outlasts_the_host_is_found_by_its_ticket() {
    const TEXT: &str =
        "on desk.came {\n  desk.open event.who as window\n  desk.note f\"window {window.id}\"\n}\n";
    let mut desk = Desk::default();
    let mut first = rules(None, TEXT).expect("the rules");
    let ada = came("desk.came", "who", "Ada");
    assert_eq!(first.event(ada, now(1)), Ok(false));
    let (mut kept, mut noted) = (None, BTreeMap::new());
    while let Some(output) = first.next_output(&mut Outlasting(&mut desk)) {
        match output {
            Output::Keep { state, .. } => kept = Some(state),
            Output::Call {
                action,
                args,
                ticket: Some(ticket),
                ..
            } => {
                assert!(kept.is_some(), "the state stands before the call");
                let gave = desk.does(&action, &args);
                noted.insert(ticket, gave);
            }
            Output::Began { .. } => {}
            other => panic!("the desk has no such rules: {other:?}"),
        }
    }
    let kept = kept.expect("a state");
    assert!(!kept.is_empty());
    first.end(End::WaitingStand, now(2));
    says(&mut first, &mut desk, now(2));

    let mut second = rules(Some(kept.bytes()), TEXT).expect("the rules again");
    let mut open = None;
    while let Some(output) = second.next_output(&mut Outlasting(&mut desk)) {
        match output {
            Output::Awaits {
                number,
                action,
                at,
                ticket,
                ..
            } => {
                // Of 0.2.0: the name of an action is shared, and is no text of its own.
                assert_eq!((&*action, at.line), ("desk.open", 2));
                open = Some((number, noted.remove(&ticket).expect("it was noted")));
            }
            Output::Began { goes_on: true, .. } => {}
            other => panic!("the desk has no such rules: {other:?}"),
        }
    }
    let (number, gave) = open.expect("a call that is awaited");
    second.call_ended(number, gave, now(3));
    says(&mut second, &mut desk, now(3));
    assert_eq!(desk.said, ["open Ada 1", "ended", "note window 7", "done"]);
}

#[test]
fn rules_with_an_error_do_not_begin() {
    match rules(None, "on desk.came { desk.opne \"mail\" }") {
        Err(NotRead::Files(files)) => {
            let [(name, findings)] = &files[..] else {
                panic!("one file")
            };
            assert_eq!((&**name, findings[0].code), ("rules.cotl", Code::NoAction));
        }
        Err(why) => panic!("the file has an error: {why}"),
        Ok(_) => panic!("the file has an error"),
    }
}

#[test]
fn the_standard_packs_and_a_pack_made_at_build_time_are_there() {
    let names: Vec<String> = cotl_std::packs()
        .iter()
        .map(|pack| pack.name().to_owned())
        .collect();
    assert_eq!(names, ["clock", "env", "file"]);
    let standard = Standard::new(env!("CARGO_MANIFEST_DIR"), Limits::default());
    let read = standard.fact("file.read", &[Value::text("packs/desk_0_1_0.json")]);
    let Some(Ok(Value::Text(text))) = read else {
        panic!("the text of a file")
    };
    assert_eq!(text.as_str(), PACK);

    let ready = packs_ready();
    let place = Place::from_json(PLACE).expect("the place");
    let ready = Host::new(place, ready).expect("the host");
    assert_eq!(ready.described_json(), host().described_json());
}

#[test]
fn a_value_is_read_and_written() {
    let written = r#"{"a": [1, 2.5, true, null, "x"]}"#;
    let value = Value::from_json(written, Limits::default()).expect("a value");
    assert_eq!(
        (value.kind(), json(&value)),
        (Kind::Record, written.to_owned())
    );
    let value = read_value("[90s, none, 1 + 1]").expect("a value");
    let Value::List(list) = &value else {
        panic!("a list")
    };
    assert_eq!(list.len(), 3);
    assert!(matches!(
        list.get(0),
        Some(Value::Duration(Duration(90_000_000)))
    ));
    assert!(list.iter().any(|one| one.equals(&Value::Int(2))));
    assert!(read_value("1 +").is_err());
    // As a file writes it, and read again without a computation.
    assert_eq!(value.written(), "[90s, none, 2]");
    assert_eq!(value.written_most(3), None);
    let again = read_literal("[90s, none, 2]").expect("a value that is written whole");
    assert!(again.equals(&value) && read_literal("1 + 1").is_none());
    assert_eq!(Value::text("a").written(), r#""a""#);
    assert_eq!(Value::text("a").shown(&Ahead(0)).expect("a text"), "a");
    assert!(Value::None.shown(&Ahead(0)).is_err());
}

#[test]
fn a_moment_has_its_fields_in_a_zone() {
    let moment = Time::parse("2026-12-28T23:30:05Z").expect("a moment");
    let zone: Arc<dyn Zone> = Arc::new(Ahead(8 * 3600));
    let of = moment.fields(&zone);
    assert_eq!((of.year, of.month, of.day), (2026, 12, 29));
    assert_eq!((of.hour, of.minute, of.second, of.weekday), (7, 30, 5, 2));
}

#[test]
fn a_value_and_a_name_from_elsewhere_are_judged_as_those_of_a_file() {
    let host = host();
    let params = host.params("desk.open").expect("the action");
    let size = params.property("size").expect("the parameter");
    assert!(size.refuses(&Value::Int(3), Taker::Named("size")).is_none());
    let taker = Taker::Parameter {
        name: "size",
        of: "desk.open",
    };
    let misfit = size.refuses(&Value::text("big"), taker).expect("no number");
    assert!(misfit.message.starts_with("`size` of `desk.open`"));
    assert_eq!(misfit.about.name(), Some("size"));
    assert_eq!(misfit.about.why(), Some(Why::Kind));
    let ready = host.fact_type("desk.ready").expect("the fact");
    let misfit = ready.refuses(&Value::Int(1), Taker::Fact("desk.ready"));
    let misfit = misfit.expect("no bool");
    assert!(misfit.message.starts_with("the fact `desk.ready`"));
    assert_eq!(misfit.about.name(), Some("desk.ready"));

    let mut nearest = Nearest::new();
    let mut names = vec!["desk.open", "desk.note"];
    assert_eq!(
        nearest.to("desk.opne", names.iter().copied()),
        ["desk.open", "desk.note"]
    );
    names.clear();
    assert!(nearest.to("desk.opne", names).is_empty());
    let wrong = "action main() {\n  desk.opne \"mail\"\n}\n";
    let found = load_with("day.cotl", wrong, &host, &mut Shelf, &mut nearest);
    let found = found.expect_err("no such action");
    assert_eq!(found[0].nearest[0], "desk.open");
    assert!(is_word("size") && !is_word("desk.open"));
}

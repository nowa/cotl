//! A run that is put away as a text while it waits, `Run::save`, and made again from it,
//! `Loaded::resume_saved`.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use cotl_core::{
    Ahead, Duration, Facts, Failure, FailureCode, Fallible, Files, Host, Loaded, Needs, Pack,
    Place, Record, Reply, Run, UseError, Used, Value, Waiting, load,
};

const DESK: &str = r#"{"pack": "desk",
  "actions": [
    {"name": "ask", "main": "text", "params": {"type": "object", "properties": {"text": {}}}},
    {"name": "fails"}],
  "facts": [
    {"name": "ready", "type": {"type": "boolean"}},
    {"name": "lines", "stream": true, "type": {"type": "string"}}],
  "events": [{"name": "came"}]}"#;

const PLACE: &str =
    r#"{"place": "p", "level": 3, "packs": ["desk"], "keeps": true, "parallel": 4}"#;

/// The files that another one uses, by their paths: each has its path for its name.
struct Given<'a>(BTreeMap<&'a str, &'a str>);

impl Files for Given<'_> {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        let text = self.0.get(path).ok_or("no such file")?;
        let (name, text) = (path.to_owned(), (*text).to_owned());
        Ok(Used { name, text })
    }
}

struct Desk;

impl Facts for Desk {
    fn fact(&mut self, _: &str, _: &[Value]) -> Fallible<Value> {
        Ok(Value::bool(false))
    }
}

fn loaded_at(place: &str, name: &str, source: &str, used: &[(&'static str, &str)]) -> Loaded {
    let desk = Pack::from_json(DESK).expect("the pack");
    let place = Place::from_json(place).expect("the place");
    let host = Host::new(place, vec![desk]).expect("the host");
    let mut files = Given(used.iter().copied().collect());
    load(name, source, &host, &mut files).unwrap_or_else(|found| panic!("{source}\n{found:#?}"))
}

fn loaded(source: &str) -> Loaded {
    loaded_at(PLACE, "a.cotl", source, &[])
}

fn goes(run: &mut Run, answer: Option<(u32, Reply)>) -> Needs {
    run.go(answer, &mut Desk, &Ahead(0))
}

fn begun(loaded: &Loaded) -> Run {
    loaded.start("main", Record::default()).expect("main")
}

/// What a run needs, in a line, with its number and what the host answers.
fn answered(needs: Needs) -> (String, Option<(u32, Reply)>) {
    match needs {
        Needs::Call {
            id, action, args, ..
        } => {
            let line = format!("{action} {}", Value::Record(args).written());
            let reply = match &*action {
                "ask" => Reply::Gave(Value::Int(7)),
                _ => Reply::Failed(Failure::new(FailureCode::Other("busy".into()), "not now")),
            };
            (line, Some((id, reply)))
        }
        Needs::Wait {
            id, time, again, ..
        } => (format!("wait {} {again}", time.0), Some((id, Reply::Go))),
        Needs::Until { id, limit, .. } => {
            (format!("until {}", limit.0), Some((id, Reply::AtLimit)))
        }
        Needs::Done(value) => (format!("done {}", value.written()), None),
        other => (format!("{other:?}"), None),
    }
}

/// What the run waits for, in the words of [`answered`].
fn waits(run: &Run) -> (String, u32) {
    match run.waits().expect("it waits") {
        Waiting::Call {
            id, action, args, ..
        } => (format!("{action} {}", Value::Record(args).written()), id),
        Waiting::Time {
            id, again, time, ..
        } => {
            let Duration(time) = time.expect("the whole time");
            (format!("wait {time} {again}"), id)
        }
        Waiting::Until { id, limit, .. } => (format!("until {}", limit.0), id),
    }
}

/// The run to its end, put away and made again by another host each time that it waits, and
/// beside it the same run without that.
fn goes_through(source: &str, begin: impl Fn(&Loaded) -> Run) -> Vec<String> {
    let first = loaded(source);
    let (mut whole, mut parts) = (begin(&first), begin(&first));
    let (mut of_whole, mut of_parts) = (goes(&mut whole, None), goes(&mut parts, None));
    let mut lines = Vec::new();
    loop {
        let ((line, reply), (other, again)) = (answered(of_whole), answered(of_parts));
        assert_eq!(line, other);
        assert_eq!(
            (whole.units(), whole.calls()),
            (parts.units(), parts.calls())
        );
        lines.push(line);
        let (Some(reply), Some((_, again))) = (reply, again) else {
            assert!(parts.save().is_err());
            return lines;
        };
        let saved = parts.save().expect("it waits");
        // To put it away changes nothing, and gives the same text again.
        assert_eq!(parts.save().as_ref(), Ok(&saved));
        parts = loaded(source).resume_saved(&saved).expect("the same file");
        let (line, id) = waits(&parts);
        assert_eq!(Some(&line), lines.last());
        assert_eq!(parts.save().as_ref(), Ok(&saved), "{line}");
        assert!(matches!(goes(&mut parts, None), Needs::Answers));
        of_whole = goes(&mut whole, Some(reply));
        of_parts = goes(&mut parts, Some((id, again)));
    }
}

const STEPS: &str = r#"action _inner(x: int) {
  wait 2m
  ask x as said
  return said
}

action main() {
  let pause = 90s
  let bytes = x"00 61 62"
  defer { ask [pause, bytes] }
  ask pause as first
  wait pause
  fails retry 1 wait 3s else { ask failed.code }
  wait until ready up to 10m else pass
  _inner first as second
  for x in [1, 2] { ask x }
  return [first, second, pause, bytes]
}
"#;

#[test]
fn a_run_goes_on_from_each_place_that_it_waits_at() {
    let begin = |loaded: &Loaded| begun(loaded);
    // The last call is one of a deferred step, and the run is not put away there.
    let steps = STEPS.replace("  defer { ask [pause, bytes] }\n", "");
    let lines = goes_through(&steps, begin);
    let second = 1_000_000;
    assert_eq!(
        lines,
        [
            "ask {text: 90s}".to_owned(),
            format!("wait {} false", 90 * second),
            "fails {}".to_owned(),
            format!("wait {} false", 3 * second),
            "fails {}".to_owned(),
            r#"ask {text: "busy"}"#.to_owned(),
            format!("until {}", 600 * second),
            format!("wait {} false", 120 * second),
            r#"ask {text: 7}"#.to_owned(),
            r#"ask {text: 1}"#.to_owned(),
            r#"ask {text: 2}"#.to_owned(),
            r#"done [7, 7, 90s, x"006162"]"#.to_owned(),
        ]
    );
}

#[test]
fn a_run_of_a_rule_goes_on() {
    let source = "on came every 5s when not ready {\n  wait 1s\n}\n";
    let first = loaded(source);
    let begin = |loaded: &Loaded| {
        loaded
            .set_off(0, Some("came"), Record::default())
            .expect("the rule")
    };
    let mut run = begin(&first);
    for expected in ["wait 1000000 false", "wait 5000000 true"] {
        let (line, reply) = answered(goes(&mut run, None));
        let line = if line == "Answers" {
            waits(&run).0
        } else {
            line
        };
        assert_eq!(line, expected);
        let saved = run.save().expect("it waits");
        run = loaded(source).resume_saved(&saved).expect("the same file");
        assert_eq!((waits(&run).0.as_str(), run.rule()), (expected, Some(0)));
        let _ = reply;
        let (id, go) = (waits(&run).1, Reply::Go);
        if expected.ends_with("false") {
            let (line, _) = answered(goes(&mut run, Some((id, go))));
            assert_eq!(line, "wait 5000000 true");
        }
    }
}

#[test]
fn a_run_that_cannot_be_put_away_says_why() {
    let why = |run: &Run| {
        let error = run.save().expect_err("no text");
        assert_eq!(
            error.to_string(),
            format!("the run cannot be put away: {}", error.message())
        );
        assert!(run.written().is_none());
        error.message().to_owned()
    };
    let at = |source: &str| {
        let loaded = loaded(source);
        let mut run = begun(&loaded);
        let needs = goes(&mut run, None);
        (run, needs)
    };
    let waits = "action main() {\n  defer { ask 1 }\n  wait 1s\n}\n";
    assert_eq!(why(&begun(&loaded(waits))), "the run has not begun");
    let (mut run, needs) = at(waits);
    assert!(run.save().is_ok());
    // Its deferred step asks, as the run comes to its end and as the host ends it.
    let Needs::Wait { id, .. } = needs else {
        panic!("{needs:?}")
    };
    let needs = goes(&mut run, Some((id, Reply::Go)));
    let Needs::Call { id, .. } = needs else {
        panic!("{needs:?}")
    };
    let other = "the run reads a stream, or waits for a call of a deferred step";
    assert_eq!(why(&run), other);
    let _ = goes(&mut run, Some((id, Reply::Gave(Value::None))));
    assert_eq!(why(&run), "the run has ended");
    let (mut run, _) = at(waits);
    let needs = run.end(&mut Desk, &Ahead(0));
    assert!(matches!(needs, Needs::Call { .. }), "{needs:?}");
    assert_eq!(why(&run), "the run is being ended");

    let (run, needs) = at("action main() {\n  for line in lines { ask line }\n}\n");
    assert!(matches!(needs, Needs::Next { .. }), "{needs:?}");
    assert_eq!(why(&run), other);
    for word in ["concurrent", "parallel"] {
        let source = format!(
            "action one(x: int) {{\n  ask x\n}}\naction main() {{\n  one x each x in [1, 2] {word} 2\n}}\n"
        );
        let (run, needs) = at(&source);
        assert!(matches!(needs, Needs::Call { .. }), "{needs:?}");
        assert_eq!(
            why(&run),
            "the run has several calls that go on side by side"
        );
    }

    // A limit, and the word of the host: each has the deferred steps left to do.
    let place = r#"{"place": "p", "level": 3, "packs": ["desk"], "calls": 1}"#;
    let source = "action main() {\n  defer { ask 0 }\n  ask 1\n  ask 2\n}\n";
    let limited = loaded_at(place, "a.cotl", source, &[]);
    let mut run = begun(&limited);
    let (_, reply) = answered(goes(&mut run, None));
    assert!(run.save().is_ok());
    let _ = goes(&mut run, reply);
    assert!(["the run has reached a limit", "the run has ended"].contains(&&*why(&run)));
    let word = Arc::new(AtomicBool::new(false));
    let mut run = begun(&loaded(
        "action main() {\n  defer { ask 0 }\n  while true { }\n}\n",
    ));
    run.stop_at(Arc::clone(&word));
    word.store(true, Ordering::Relaxed);
    let _ = goes(&mut run, None);
    assert!(run.is_stopped());
    assert!(["the run is being ended", "the run has ended"].contains(&&*why(&run)));
}

#[test]
fn a_run_goes_on_with_the_same_files_alone() {
    let source = "use \"lib.cotl\" as lib\naction main() {\n  lib.pauses\n}\n";
    let lib = "action pauses() {\n  wait 1s\n}\n";
    let given =
        |name: &str, source: &str, lib: &str| loaded_at(PLACE, name, source, &[("lib.cotl", lib)]);
    let first = given("a.cotl", source, lib);
    let mut run = begun(&first);
    let _ = goes(&mut run, None);
    let saved = run.save().expect("it waits");
    assert!(given("a.cotl", source, lib).resume_saved(&saved).is_ok());
    for other in [
        given("b.cotl", source, lib),
        given("a.cotl", &format!("{source}# more\n"), lib),
        given("a.cotl", source, &lib.replace("1s", "2s")),
        given("a.cotl", source, &format!("# first\n{lib}")),
    ] {
        let error = other.resume_saved(&saved).expect_err("another file");
        assert_eq!(error.code(), FailureCode::Refused);
        assert!(
            error.message().contains("is another one than when"),
            "{error}"
        );
    }
    // The same files at a place that no longer takes the run.
    let flat = PLACE.replace("\"parallel\"", "\"limits\": {\"depth\": 1}, \"parallel\"");
    let flat = loaded_at(&flat, "a.cotl", source, &[("lib.cotl", lib)]);
    let error = flat.resume_saved(&saved).expect_err("too deep");
    assert_eq!(error.code(), FailureCode::Refused);
    assert!(!error.message().contains("is another one"), "{error}");
}

#[test]
fn a_text_that_is_no_run_is_told() {
    let source = "action main() {\n  wait 1s\n}\n";
    let loaded = loaded(source);
    let mut run = begun(&loaded);
    let _ = goes(&mut run, None);
    let saved = run.save().expect("it waits");
    let (head, bytes) = saved.rsplit_once(' ').expect("the bytes");
    let bytes = cotl_core::tools::read_base64(bytes).expect("base64");
    let with = |bytes: &[u8]| {
        let mut text = format!("{head} ");
        cotl_core::tools::write_base64(bytes, &mut text);
        text
    };
    assert_eq!(with(&bytes), saved);
    let mut others = vec![
        String::new(),
        "cotl run 2 ".to_owned(),
        "cotl run 2 x y".to_owned(),
        head.to_owned(),
        format!("{saved}\n"),
        format!(" {saved}"),
        saved.replace("run 2", "run 1"),
        saved.replace("run 2", "run 3"),
        with(&[&*bytes, &[0]].concat()),
        with(&[]),
    ];
    others.extend((0..saved.len()).map(|end| saved[..end].to_owned()));
    for other in others {
        let error = loaded.resume_saved(&other).expect_err("no run");
        assert_eq!(error.code(), FailureCode::BadInput, "{other}");
        assert_eq!(error.message(), "this is no run that was put away");
    }
    // Bytes that were changed give no run or some run, and never a panic.
    for at in 0..bytes.len() {
        for change in [1, 0x80, 0xff] {
            let mut bytes = bytes.clone();
            bytes[at] ^= change;
            let _ = loaded.resume_saved(&with(&bytes));
        }
    }
}

/// Each line is a run that a released version put away, at `wait 5s` of this file. A later
/// version goes on with each: no line of it is changed or taken away.
#[test]
fn a_run_of_an_earlier_version_goes_on() {
    let source = "action main() {\n  let pause = 90s\n  ask 2\n  wait 5s\n  return pause\n}\n";
    for saved in include_str!("saved.txt").lines() {
        let mut run = loaded(source).resume_saved(saved).expect("the run");
        let (line, id) = waits(&run);
        assert_eq!(line, "wait 5000000 false");
        assert_eq!(run.calls(), 1);
        let needs = goes(&mut run, Some((id, Reply::Go)));
        let Needs::Done(gave) = needs else {
            panic!("{needs:?}")
        };
        assert_eq!(gave.written(), "90s");
    }
    // What this version writes is the last of them.
    let loaded = loaded(source);
    let mut run = begun(&loaded);
    let (_, reply) = answered(goes(&mut run, None));
    let _ = goes(&mut run, reply);
    let saved = run.save().expect("it waits");
    assert_eq!(Some(&*saved), include_str!("saved.txt").lines().last());
}

//! A `for` over a stream at a place whose runs end by their limits: a stream may have no end,
//! so the units of a run are not counted anew by a wait while it goes through one.

use std::collections::VecDeque;

use cotl_core::{
    Ahead, Facts, Failure, FailureCode, Fallible, Files, Host, Needs, Pack, Place, Record, Reply,
    UseError, Used, Value, load,
};

const FEED: &str = r#"{"pack": "feed",
  "facts": [
    {"name": "feed.lines", "type": {"type": "string"}, "stream": true},
    {"name": "feed.ready", "type": {"type": "boolean"}}
  ],
  "actions": [
    {"name": "feed.note", "main": "text", "params": {"type": "object",
      "properties": {"text": {"type": "string"}}, "required": ["text"]}}
  ]}"#;

struct NoFiles;

impl Files for NoFiles {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Err(format!("no file `{path}`").into())
    }
}

/// `feed.ready` is so each second time that it is read.
struct Feed(bool);

impl Facts for Feed {
    fn fact(&mut self, _: &str, _: &[Value]) -> Fallible<Value> {
        self.0 = !self.0;
        Ok(Value::bool(!self.0))
    }
}

/// How a run of `main` ends at a place of this level with 500 units, and how many elements of
/// a stream it was given, which has so many.
fn ended(level: u8, source: &str, elements: u32) -> (String, u32) {
    let place = format!(
        r#"{{"place": "p", "level": {level}, "packs": ["feed"], "units": 500, "calls": 100000, "parallel": 2}}"#
    );
    let host = Host::new(
        Place::from_json(&place).expect("the place"),
        vec![Pack::from_json(FEED).expect("the pack")],
    );
    let loaded = load("a.cotl", source, &host.expect("the host"), &mut NoFiles)
        .unwrap_or_else(|findings| panic!("{source}\n{findings:#?}"));
    let mut run = loaded.start("main", Record::default()).expect("the action");
    let (mut feed, mut given, mut asked) = (Feed(false), 0, 0);
    // What is asked is answered in its order, once nothing more is asked for: so uses beside
    // one another take turns.
    let mut answers = VecDeque::new();
    let mut needs = run.go(None, &mut feed, &Ahead(0));
    loop {
        asked += 1;
        assert!(asked < 60_000, "{source}: it goes on and on");
        let (id, reply) = match &needs {
            Needs::Answers => {
                let answer = answers.pop_front().expect("something was asked");
                needs = run.go(Some(answer), &mut feed, &Ahead(0));
                continue;
            }
            Needs::Next { id, .. } if given == elements => (*id, Reply::Ended),
            Needs::Next { id, .. } => {
                given += 1;
                (*id, Reply::Gave(Value::text("x")))
            }
            Needs::Call { id, args, .. } => match args.get_str("text") {
                Some(text) if text.equals(&Value::text("fail")) => {
                    let failure = Failure::new(FailureCode::Failed, "no".to_owned());
                    (*id, Reply::Failed(failure))
                }
                _ => (*id, Reply::Gave(Value::None)),
            },
            Needs::Wait { id, .. } | Needs::Until { id, .. } | Needs::Close { id, .. } => {
                (*id, Reply::Go)
            }
            Needs::Done(_) => return ("done".to_owned(), given),
            Needs::Failed(failure) => return (failure.code.as_str().to_owned(), given),
            other => panic!("{source}: {other:?}"),
        };
        answers.push_back((id, reply));
        needs = run.go(None, &mut feed, &Ahead(0));
    }
}

/// Each of these waits again and again inside its loop, and nothing but the units ends it.
#[test]
fn no_wait_begins_the_units_anew_while_a_run_goes_through_a_stream() {
    for (what, source) in [
        (
            "a wait",
            "action main() {\n  for _line in feed.lines { wait 1s }\n}\n",
        ),
        (
            "a wait in an action that the loop uses",
            "action main() {\n  for _line in feed.lines { _pause }\n}\n\naction _pause() { wait 1s }\n",
        ),
        (
            "a wait in a loop inside the loop",
            "action main() {\n  for _line in feed.lines {\n    for _n in range(2) { wait 1s }\n  }\n}\n",
        ),
        (
            "a stream in a stream",
            "action main() {\n  for _line in feed.lines {\n    for _other in feed.lines take 1 { wait 1s }\n    wait 1s\n  }\n}\n",
        ),
        (
            "a wait until",
            "action main() {\n  for _line in feed.lines { wait until feed.ready up to 1s }\n}\n",
        ),
        (
            "the wait of a retry",
            "action main() {\n  for _line in feed.lines { feed.note \"fail\" retry 2 wait 1s else { } }\n}\n",
        ),
        (
            "the waits of uses beside one another",
            "action main() {\n  for _line in feed.lines { _pause each _n in [0, 1] concurrent 2 }\n}\n\naction _pause() { wait 1s }\n",
        ),
    ] {
        for level in [2, 3] {
            let (end, given) = ended(level, source, 2_000);
            if level == 2 {
                assert!(end == "limit" && given < 500, "{what}: {end} after {given}");
            } else {
                assert!(
                    end == "done" && given >= 2_000,
                    "{what}: {end} after {given}"
                );
            }
        }
    }
}

/// One use goes through the stream, and the other one waits: it is one run, with one count.
#[test]
fn a_wait_beside_a_stream_does_not_begin_them_anew_either() {
    let source = "action main() {\n  _use n=n each n in [0, 1] concurrent 2\n}\n\n\
                  action _use(n: int) {\n  if n == 0 {\n    for _line in feed.lines { }\n  } else {\n    for _n in range(150) { wait 1s }\n  }\n}\n";
    assert_eq!(ended(2, source, 150).0, "limit");
    assert_eq!(ended(3, source, 150).0, "done");
}

/// Once the loop is over, a wait begins the units anew as before, however it ended.
#[test]
fn a_wait_begins_them_anew_once_the_loop_is_over() {
    let waits = "  for _n in range(400) { wait 1s }\n";
    for (what, first) in [
        ("there was no loop", ""),
        ("the stream ended", "  for _line in feed.lines { }\n"),
        (
            "the loop took no more",
            "  for _line in feed.lines take 1 { }\n",
        ),
        (
            "the loop took none",
            "  for _line in feed.lines take 0 { }\n",
        ),
        ("it was left", "  for _line in feed.lines { break }\n"),
        ("its action failed", "  _fails else { }\n"),
        ("its action returned", "  _returns\n"),
    ] {
        let source = format!(
            "action main() {{\n{first}{waits}}}\n\n\
             action _fails() {{\n  for _line in feed.lines {{ feed.note \"fail\" }}\n}}\n\n\
             action _returns() {{\n  for _line in feed.lines {{ return 1 }}\n  return 0\n}}\n"
        );
        assert_eq!(ended(2, &source, 20).0, "done", "{what}");
    }
}

//! Where a run says that it is: each call that it asks its host for, and the step that
//! failed, with the file and the line.

use cotl_core::{
    Ahead, Facts, Failure, FailureCode, Fallible, Files, Host, Needs, Pack, Place, Record, Reply,
    UseError, Used, Value, load,
};

/// A host with one file beside the script, and the desk of the made files as its pack.
struct OneFile;

impl Files for OneFile {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        if path == "lib.cotl" {
            return Ok(Used {
                name: "lib.cotl".to_owned(),
                text:
                    "# A file that is used.\n\naction tidy(what) {\n  say what\n  boom \"lib\"\n}\n"
                        .to_owned(),
            });
        }
        Err(format!("no file `{path}`").into())
    }
}

struct NoFacts;

impl Facts for NoFacts {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        Err(Failure::new(
            FailureCode::NotThere,
            format!("no fact `{name}`"),
        ))
    }
}

fn host() -> Host {
    let place = r#"{"place": "run", "level": 3, "packs": ["desk"], "parallel": 4}"#;
    let pack = Pack::from_json(cotl_made::DESK).expect("the pack");
    Host::new(Place::from_json(place).expect("the place"), vec![pack]).expect("the host")
}

/// Runs `main` of a script. `boom` fails with its code, and every other action gives
/// nothing. What is given back: the line of each call as `action@file:line`, and the
/// failure of the run with its place, where it failed.
fn run(source: &str) -> (Vec<String>, Option<(String, Option<String>)>) {
    let loaded = load("main.cotl", source, &host(), &mut OneFile)
        .unwrap_or_else(|found| panic!("{found:#?}\n{source}"));
    let mut run = loaded.start("main", Record::default()).expect("main");
    let mut calls = Vec::new();
    let mut answer = None;
    loop {
        match run.go(answer.take(), &mut NoFacts, &Ahead(0)) {
            Needs::Call {
                id,
                action,
                args,
                at,
                ..
            } => {
                calls.push(format!("{action}@{}:{}", at.file, at.line));
                let reply = match (action.as_str(), args.get_str("code")) {
                    ("boom", Some(Value::Text(code))) => Reply::Failed(Failure::new(
                        FailureCode::named(code.as_str()),
                        "it went wrong",
                    )),
                    _ => Reply::Gave(Value::None),
                };
                answer = Some((id, reply));
            }
            Needs::Done(_) => return (calls, None),
            Needs::Failed(failure) => {
                let at = failure
                    .at
                    .as_ref()
                    .map(|at| format!("{}:{}", at.file, at.line));
                return (calls, Some((failure.code.as_str().to_owned(), at)));
            }
            other => panic!("{other:?}"),
        }
    }
}

fn failed(code: &str, at: &str) -> Option<(String, Option<String>)> {
    Some((code.to_owned(), Some(at.to_owned())))
}

#[test]
fn a_call_and_a_failure_say_their_file_and_their_line() {
    let (calls, ended) = run(
        "# A script.\naction main() {\n  say \"a\"\n  if true {\n    boom \"x\"\n  }\n  say \"not reached\"\n}\n",
    );
    assert_eq!(calls, ["say@main.cotl:3", "boom@main.cotl:5"]);
    assert_eq!(ended, failed("x", "main.cotl:5"));
}

#[test]
fn a_failure_that_is_taken_has_no_place_and_ends_no_run() {
    let (calls, ended) = run(
        "action main() {\n  boom \"x\" else pass\n  boom \"y\" else {\n    say failed.code\n  }\n}\n",
    );
    assert_eq!(
        calls,
        ["boom@main.cotl:2", "boom@main.cotl:3", "say@main.cotl:4"]
    );
    assert_eq!(ended, None);
}

#[test]
fn the_innermost_step_that_failed_is_the_place() {
    // The step of an action of the file that the entry uses, and not the use.
    let (calls, ended) = run(
        "action main() {\n  _inner\n}\n\naction _inner() {\n  say \"in\"\n  boom \"deep\"\n}\n",
    );
    assert_eq!(calls, ["say@main.cotl:6", "boom@main.cotl:7"]);
    assert_eq!(ended, failed("deep", "main.cotl:7"));

    // A step of a file that the script uses is in that file.
    let (calls, ended) = run("use \"lib.cotl\" as lib\n\naction main() {\n  lib.tidy \"it\"\n}\n");
    assert_eq!(calls, ["say@lib.cotl:4", "boom@lib.cotl:5"]);
    assert_eq!(ended, failed("lib", "lib.cotl:5"));
}

#[test]
fn a_step_that_fails_without_its_host_has_its_line() {
    let (_, ended) = run("action main() {\n  let x = 1\n\n  fail \"no\"\n}\n");
    assert_eq!(ended, failed("failed", "main.cotl:4"));
    let (_, ended) = run("action main() {\n  let list = [1]\n  let x = list[5]\n}\n");
    assert_eq!(ended, failed("not_there", "main.cotl:3"));
    let (_, ended) = run(
        "action main() {\n  for n in [1, 2] {\n    if n == 2 { fail {code: \"two\", message: \"\"} }\n  }\n}\n",
    );
    assert_eq!(ended, failed("two", "main.cotl:3"));
    // A step that goes over lines is told by its first.
    let (_, ended) = run("action main() {\n  boom \"late\"\n    retry 1\n}\n");
    assert_eq!(ended, failed("late", "main.cotl:2"));
}

#[test]
fn the_uses_of_a_call_for_each_element_say_the_line_of_the_call() {
    let (calls, ended) =
        run("action main() {\n  say \"x\"\n  boom c each c in [\"a\", \"b\"] concurrent 2\n}\n");
    // This host answers each call before it goes on, so the uses follow one another,
    // and after the first that failed no further one begins.
    assert_eq!(calls, ["say@main.cotl:2", "boom@main.cotl:3"]);
    assert_eq!(ended, failed("a", "main.cotl:3"));
    let (calls, ended) =
        run("action main() {\n  say c each c in [\"a\", \"b\"]\n  boom \"end\"\n}\n");
    assert_eq!(
        calls,
        ["say@main.cotl:2", "say@main.cotl:2", "boom@main.cotl:3"]
    );
    assert_eq!(ended, failed("end", "main.cotl:3"));
}

#[test]
fn a_failure_in_a_deferred_step_has_the_line_of_that_step() {
    let (calls, ended) =
        run("action main() {\n  defer {\n    boom \"tidy\"\n  }\n  say \"work\"\n}\n");
    assert_eq!(calls, ["say@main.cotl:5", "boom@main.cotl:3"]);
    assert_eq!(ended, failed("tidy", "main.cotl:3"));
}

#[test]
fn a_step_inside_a_loop_that_waits_for_nothing_has_its_own_line() {
    // The loop is done as a whole by the rows of the engine, and its step that failed
    // is told all the same, also where a function of the file failed inside it.
    let (_, ended) = run(
        "fn third(list) = list[2]\n\naction main() {\n  let total = 0\n  for n in [[1, 2, 3], [4]] {\n    set total += 1\n    if total > 0 {\n      let x = third(n)\n    }\n  }\n}\n",
    );
    assert_eq!(ended, failed("not_there", "main.cotl:8"));
    // A function with steps: the step of the function that failed.
    let (_, ended) = run(
        "fn pick(list) {\n  let first = list[0]\n  return list[9]\n}\n\naction main() {\n  while true {\n    let x = pick([1])\n  }\n}\n",
    );
    assert_eq!(ended, failed("not_there", "main.cotl:3"));
    // The head of a loop inside a block that is done as a whole.
    let (_, ended) = run(
        "action main() {\n  if true {\n    let a = 1\n    for n in [[1]][3] {\n      let b = 2\n    }\n  }\n}\n",
    );
    assert_eq!(ended, failed("not_there", "main.cotl:4"));
}

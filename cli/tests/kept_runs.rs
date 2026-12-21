//! `cotl serve --state FOLDER` and the runs that wait (RFC 0019, "State that stays" and
//! "State"; RFC 0017, "The language: rules"): a run that waits for a time is written
//! down, and goes on when the host is started again, whether the host before was
//! killed, was ended by a signal, or ended with its source.

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, ChildStdout, Command, Output, Stdio};
use std::time::{Duration, Instant};

/// A folder of one test, which is removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("cotl-runs-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("the folder is made");
        Self(folder)
    }

    fn file(&self, name: &str, text: &str) -> String {
        let path = self.0.join(name);
        std::fs::write(&path, text).expect("the file is written");
        path.to_str().expect("a path of UTF-8").to_owned()
    }

    fn path(&self, name: &str) -> String {
        let path = self.0.join(name);
        path.to_str().expect("a path of UTF-8").to_owned()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn cotl() -> Command {
    Command::new(env!("CARGO_BIN_EXE_cotl"))
}

/// A source that gives one event and stays: it writes an empty line each second, which
/// sets off no rule of these tests, and which ends it once nothing reads its lines.
const ONE_EVENT: &str = "echo a; while sleep 1; do echo; done";
/// A source that gives no event and stays, in the same way.
const NO_EVENT: &str = "while sleep 1; do echo; done";

/// The words of a host on one file, with a folder of state and a shell text as the
/// source of the events `tick`.
fn words<'w>(state: &'w str, file: &'w str, source: &'w str) -> Vec<&'w str> {
    vec![
        "--state", state, "--lines", "tick", file, "--", "sh", "-c", source,
    ]
}

/// Starts the host, with what it prints to be read line by line.
fn started(words: &[&str]) -> (Child, BufReader<ChildStdout>) {
    let mut host = cotl()
        .arg("serve")
        .args(words)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .expect("the tool starts");
    let printed = BufReader::new(host.stdout.take().expect("its output"));
    (host, printed)
}

/// The host with its words, to its end.
fn served(words: &[&str]) -> Output {
    cotl()
        .arg("serve")
        .args(words)
        .stdin(Stdio::null())
        .output()
        .expect("the tool starts")
}

fn line(printed: &mut BufReader<ChildStdout>) -> String {
    let mut line = String::new();
    printed.read_line(&mut line).expect("a line");
    line
}

/// What the host prints from here to its end.
fn rest(printed: &mut BufReader<ChildStdout>) -> String {
    let mut rest = String::new();
    while printed.read_line(&mut rest).expect("a line") > 0 {}
    rest
}

fn out(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn err(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// The names of what a folder holds, in their order.
fn held(folder: &str) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .expect("the folder")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

/// Whether the folder holds a file of state: of these tests' files, which keep no
/// value, it is there for as long as a run is written down.
fn is_written(state: &str) -> bool {
    held(state).iter().any(|name| name.ends_with(".state"))
}

/// Waits until a run is written down in the folder.
fn written(state: &str) {
    let began = Instant::now();
    while !is_written(state) {
        assert!(
            began.elapsed() < Duration::from_secs(10),
            "no run was written down"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Ends a host with TERM, and gives its status.
fn ended(host: &mut Child) -> Option<i32> {
    let sent = Command::new("kill")
        .args(["-TERM", &host.id().to_string()])
        .status()
        .expect("kill starts");
    assert!(sent.success());
    host.wait().expect("the host ends").code()
}

fn running(words: &str) -> String {
    let found = Command::new("pgrep")
        .args(["-axf", words])
        .output()
        .expect("pgrep starts");
    String::from_utf8_lossy(&found.stdout).into_owned()
}

const WAITS: &str = r#"on tick when event.line != "" {
  defer { out.print "put off" }
  let who = event.line
  out.print f"begins {who}"
  wait 3s
  out.print f"goes on {who}"
}
"#;

#[test]
fn a_run_that_waits_goes_on_after_its_host_was_killed() {
    let scratch = Scratch::new("killed");
    let file = scratch.file("rules.cotl", WAITS);
    let state = scratch.path("state");
    let (mut host, mut printed) = started(&words(&state, &file, ONE_EVENT));
    assert_eq!(line(&mut printed), "begins a\n");
    let began = Instant::now();
    written(&state);
    // The host is killed while the run waits: it does nothing more, and no deferred
    // step is done.
    host.kill().expect("killed");
    host.wait().expect("the host has ended");
    assert_eq!(rest(&mut printed), "");
    std::thread::sleep(Duration::from_millis(1500));
    // The next host takes the run up where it waited, with its names and with its
    // deferred step still ahead of it.
    let (mut host, mut printed) = started(&words(&state, &file, NO_EVENT));
    assert_eq!(line(&mut printed), "goes on a\n");
    let took = began.elapsed();
    assert_eq!(line(&mut printed), "put off\n");
    // The time that passed while no host ran counts as passed: the wait ends 3 s
    // after it began, and not 3 s after the second host started.
    assert!(
        took > Duration::from_millis(2800) && took < Duration::from_millis(4300),
        "{took:?}"
    );
    assert_eq!(ended(&mut host), Some(0));
    assert_eq!(rest(&mut printed), "");
    // A run that has gone on is written down no longer.
    assert_eq!(held(&state), ["cotl-state"]);
}

#[test]
fn a_run_that_went_on_from_its_wait_is_lost_with_a_host_that_is_killed() {
    let scratch = Scratch::new("lost");
    let file = scratch.file(
        "rules.cotl",
        r#"on tick when event.line != "" {
  out.print "begins"
  wait 300ms
  out.print "goes on"
  proc.run ["sleep", "2"]
  out.print "never"
}
"#,
    );
    let state = scratch.path("state");
    let (mut host, mut printed) = started(&words(&state, &file, ONE_EVENT));
    assert_eq!(line(&mut printed), "begins\n");
    assert_eq!(line(&mut printed), "goes on\n");
    // What was written of the run was let go before the run used an action: by the
    // time its line is read, the folder holds the run no longer. The program of its
    // step is left behind by a host that is killed, and ends by itself.
    assert!(!is_written(&state));
    host.kill().expect("killed");
    host.wait().expect("the host has ended");
    // The next host does none of its steps a second time.
    let second = served(&words(&state, &file, "sleep 0.6"));
    assert_eq!(second.status.code(), Some(0), "{}", err(&second));
    assert_eq!(out(&second), "");
    assert_eq!(err(&second), "");
}

#[test]
fn at_a_signal_a_run_that_is_written_down_stays_and_another_is_ended() {
    let scratch = Scratch::new("signal");
    let file = scratch.file("rules.cotl", &WAITS.replace("wait 3s", "wait 1s"));
    let state = scratch.path("state");
    let (mut host, mut printed) = started(&words(&state, &file, ONE_EVENT));
    assert_eq!(line(&mut printed), "begins a\n");
    written(&state);
    // The run is not ended: its deferred step is not done, and it stays written.
    assert_eq!(ended(&mut host), Some(0));
    assert_eq!(rest(&mut printed), "");
    assert!(is_written(&state));
    let (mut host, mut printed) = started(&words(&state, &file, NO_EVENT));
    assert_eq!(line(&mut printed), "goes on a\n");
    assert_eq!(line(&mut printed), "put off\n");
    assert_eq!(ended(&mut host), Some(0));
    assert_eq!(held(&state), ["cotl-state"]);

    // A run that started a program holds what no text says: it is not written down,
    // and a signal ends it as it ends a run of a host that keeps nothing.
    let holds = scratch.file(
        "holds.cotl",
        r#"on tick when event.line != "" {
  defer { out.print "put off" }
  proc.start ["sleep", "39.4711"]
  out.print "begins"
  wait 1h
}
"#,
    );
    let (mut host, mut printed) = started(&words(&state, &holds, ONE_EVENT));
    assert_eq!(line(&mut printed), "begins\n");
    std::thread::sleep(Duration::from_millis(300));
    assert!(!is_written(&state));
    assert_eq!(ended(&mut host), Some(0));
    assert_eq!(rest(&mut printed), "put off\n");
    assert_eq!(running("sleep 39.4711"), "");
}

#[test]
fn a_run_that_waits_stays_when_the_host_ends_with_its_source() {
    let scratch = Scratch::new("source");
    let file = scratch.file(
        "rules.cotl",
        r#"on tick mode queue 3 {
  defer { out.print "put off" }
  out.print f"begins {event.line}"
  wait 1s
  out.print f"goes on {event.line}"
}
"#,
    );
    let state = scratch.path("state");
    // The source ends while the run of `a` waits, and `b` waits its turn. The host
    // does not stay for the run, which is written down; what waited its turn behind
    // it is let go, since a host that is started again takes up runs and no events.
    let began = Instant::now();
    let first = served(&words(&state, &file, "printf '%s\\n' a b"));
    assert_eq!(first.status.code(), Some(0), "{}", err(&first));
    assert_eq!(out(&first), "begins a\n");
    assert_eq!(err(&first), "");
    assert!(began.elapsed() < Duration::from_millis(900));
    assert!(is_written(&state));
    // The next host says with `--trace` that it took the run up.
    let mut again = vec!["--trace"];
    again.extend(words(&state, &file, "sleep 1.5"));
    let second = served(&again);
    assert_eq!(second.status.code(), Some(0), "{}", err(&second));
    assert_eq!(out(&second), "goes on a\nput off\n");
    assert!(
        err(&second).contains("rules.cotl:1: a run that waited goes on\n"),
        "{}",
        err(&second)
    );
    assert_eq!(held(&state), ["cotl-state"]);
}

#[test]
fn held_and_every_go_on_when_the_host_is_started_again() {
    let scratch = Scratch::new("held");
    let file = scratch.file(
        "rules.cotl",
        r#"keep rounds = 0

fn flagged(name) = file.exists(path.join([script.dir, name]))

# The condition holds on, over the time in which no host runs.
on tick held 1500ms when flagged("stays") {
  out.print "held"
}

# It holds no longer when the next host looks.
on tick held 1500ms when flagged("goes") {
  out.print "never"
}

on tick every 400ms when flagged("stays") and rounds < 4 {
  set rounds += 1
  out.print f"round {rounds}"
}
"#,
    );
    let state = scratch.path("state");
    let (stays, goes) = (scratch.file("stays", ""), scratch.file("goes", ""));
    let (mut host, mut printed) = started(&words(&state, &file, "echo a; exec sleep 3"));
    assert_eq!(line(&mut printed), "round 1\n");
    assert_eq!(line(&mut printed), "round 2\n");
    // The host is killed in the wait after the second round. Its source is left
    // behind, and ends by itself.
    std::thread::sleep(Duration::from_millis(150));
    host.kill().expect("killed");
    host.wait().expect("the host has ended");
    std::fs::remove_file(&goes).expect("removed");
    // The next host has no event. The rounds go on from the kept value, each `held`
    // looks at once at what it waits for, and the one that still holds ends when
    // its time has passed since the event.
    let second = served(&words(&state, &file, "sleep 2.5"));
    assert_eq!(second.status.code(), Some(0), "{}", err(&second));
    assert_eq!(err(&second), "");
    let said = out(&second);
    let mut lines: Vec<&str> = said.lines().collect();
    lines.sort_unstable();
    assert_eq!(lines, ["held", "round 3", "round 4"], "{said}");
    // Nothing of it is taken up a second time.
    let third = served(&words(&state, &file, "true"));
    assert_eq!(out(&third), "", "{}", err(&third));
    assert_eq!(err(&third), "");
    drop(stays);
}

#[test]
fn a_run_whose_file_is_no_longer_the_same_is_let_go() {
    let scratch = Scratch::new("changed");
    let text = WAITS.replace("wait 3s", "wait 1h");
    let file = scratch.file("rules.cotl", &text);
    let state = scratch.path("state");
    let (mut host, mut printed) = started(&words(&state, &file, ONE_EVENT));
    assert_eq!(line(&mut printed), "begins a\n");
    written(&state);
    host.kill().expect("killed");
    host.wait().expect("the host has ended");
    // The file has one more line at its end: the run is not taken up, the host says
    // so, and the deferred step of the run is not done.
    scratch.file("rules.cotl", &format!("{text}# One more line.\n"));
    let second = served(&words(&state, &file, "true"));
    assert_eq!(second.status.code(), Some(0), "{}", err(&second));
    assert_eq!(out(&second), "");
    let said = err(&second);
    assert!(
        said.contains("rules.cotl:1: a run that waited is let go: the file ")
            && said.ends_with("rules.cotl is no longer the same\n"),
        "{said}"
    );
    assert_eq!(held(&state), ["cotl-state"]);

    // So it is with a file that the file of the rule uses, in whose action the run
    // waits.
    scratch.file(
        "lib.cotl",
        "action rest() {\n  wait 1s\n  return \"rested\"\n}\n",
    );
    let uses = scratch.file(
        "uses.cotl",
        "use \"lib.cotl\" as lib\n\non tick when event.line != \"\" {\n  out.print \"begins\"\n  lib.rest as gave\n  out.print gave\n}\n",
    );
    let (mut host, mut printed) = started(&words(&state, &uses, ONE_EVENT));
    assert_eq!(line(&mut printed), "begins\n");
    written(&state);
    host.kill().expect("killed");
    host.wait().expect("the host has ended");
    // With the files as they were, the run goes on inside the action of the file
    // that is used.
    let (mut host, mut printed) = started(&words(&state, &uses, NO_EVENT));
    assert_eq!(line(&mut printed), "rested\n");
    assert_eq!(ended(&mut host), Some(0));
    assert_eq!(held(&state), ["cotl-state"]);
    // Once more, and the file that is used is another by the time of the next host.
    let (mut host, mut printed) = started(&words(&state, &uses, ONE_EVENT));
    assert_eq!(line(&mut printed), "begins\n");
    written(&state);
    host.kill().expect("killed");
    host.wait().expect("the host has ended");
    scratch.file(
        "lib.cotl",
        "action rest() {\n  wait 1s\n  return \"other\"\n}\n",
    );
    let second = served(&words(&state, &uses, "sleep 1.3"));
    assert_eq!(out(&second), "", "{}", err(&second));
    let said = err(&second);
    assert!(
        said.contains("uses.cotl:3: a run that waited is let go: the file ")
            && said.ends_with("lib.cotl is no longer the same\n"),
        "{said}"
    );
}

#[test]
fn a_run_past_what_the_place_keeps_fails_where_it_would_have_waited() {
    let scratch = Scratch::new("most");
    let file = scratch.file(
        "rules.cotl",
        r#"on tick {
  defer { out.print "put off" }
  out.print "begins"
  wait 1h
  out.print "never"
}
"#,
    );
    let place = scratch.file(
        "place.json",
        r#"{"place": "small", "level": 2, "packs": ["out"], "units": 100000, "calls": 100, "limits": {"kept": 40}}"#,
    );
    let lines = scratch.file("lines", "a\n");
    let state = scratch.path("state");
    let ended = served(&[
        "--state", &state, "--place", &place, "--lines", "tick", &file, "--", "cat", &lines,
    ]);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    // What is written of a run is more than 40 bytes: the run fails with `limit` at
    // its `wait`, and leaves its blocks with its deferred steps.
    assert_eq!(out(&ended), "begins\nput off\n");
    assert!(
        err(&ended).contains(
            "rules.cotl:4: failed: limit: with this run that waits, what is kept for the file would be more than the 40 bytes that the place keeps for a file"
        ),
        "{}",
        err(&ended)
    );
    assert_eq!(held(&state), ["cotl-state"]);
}

#[test]
fn a_run_that_failed_where_it_would_have_waited_is_over_before_the_next_event() {
    let scratch = Scratch::new("over");
    let place = scratch.file(
        "place.json",
        r#"{"place": "small", "level": 2, "packs": ["out"], "units": 100000, "calls": 100, "limits": {"kept": 40}}"#,
    );
    // Two events in one write of the source: the host reads them together.
    let lines = scratch.file("lines", "a\nb\n");
    let rules = |mode: &str| {
        format!(
            "on tick{mode} {{\n  defer {{ out.print \"put off\" }}\n  out.print \"begins\"\n  wait 1h\n  out.print \"never\"\n}}\n"
        )
    };
    for mode in ["", " mode restart"] {
        let file = scratch.file("rules.cotl", &rules(mode));
        let state = scratch.path(&format!("state{}", mode.len()));
        let ended = served(&[
            "--state", &state, "--place", &place, "--lines", "tick", &file, "--", "cat", &lines,
        ]);
        assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
        // The first run failed at its `wait` and has ended, with its deferred steps,
        // when the second event is looked at: the rule is not running, so the event
        // sets it off whatever its `mode`, and no run is ended for another.
        assert_eq!(
            out(&ended),
            "begins\nput off\nbegins\nput off\n",
            "{mode}: {}",
            err(&ended)
        );
        let said = err(&ended);
        assert_eq!(
            said.matches("rules.cotl:4: failed: limit: ").count(),
            2,
            "{mode}: {said}"
        );
    }
}

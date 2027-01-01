//! `cotl serve` with uses of calls with `parallel` in threads of the host (RFC 0019, "The run
//! of a rule"): what else the host does meanwhile, what their run has of them, the limits that
//! they have together, and how they end with their run and with the host.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

mod common;

use common::{Printed, Running, Starts, nothing_reads, own_time, running_as};

/// A folder of one test, which is removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let folder = common::temp_dir().join(format!("cotl-cores-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("the folder is made");
        Self(folder)
    }

    fn path(&self, name: &str) -> String {
        let path = self.0.join(name);
        path.to_str().expect("a path of UTF-8").to_owned()
    }

    /// Writes a file, in which `HERE` stands for the folder.
    fn file(&self, name: &str, text: &str) -> String {
        let path = self.path(name);
        let text = text.replace("HERE", self.0.to_str().expect("a path of UTF-8"));
        std::fs::write(&path, text).expect("the file is written");
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The host on a file of rules, with a shell as its source, which prints `job` lines.
fn host(words: &[&str], file: &str, source: &str) -> Running {
    common::command(env!("CARGO_BIN_EXE_cotl"))
        .arg("serve")
        .args(words)
        .args([file, "--lines", "job", "--", "sh", "-c", source])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .started()
}

/// The same, to its end, which comes before a minute has passed.
fn served(words: &[&str], file: &str, source: &str) -> Output {
    host(words, file, source).ended_within(Duration::from_secs(60))
}

/// The file of a place of level 3, which has `while`, with these limits. With an amount of
/// units a run has one with its uses, as at the place `serve`.
fn with_while(scratch: &Scratch, limits: &str) -> String {
    let text = format!(
        r#"{{"place": "long", "level": 3, "packs": ["clock", "env", "file", "files", "proc", "out", "script"],
            "only": ["clock.*", "env", "file.*", "proc.*", "out.*", "script.path", "script.here"], "parallel": 8, {limits}}}"#
    );
    scratch.file("place.json", &text)
}

/// More units than a test can take.
const NO_END: &str = r#""units": 1000000000000000, "calls": 1000000"#;

/// Waits until a run has made this file.
fn is_there(path: &str) {
    let began = Instant::now();
    while !Path::new(path).exists() {
        assert!(began.elapsed() < common::WITHIN, "no run made {path}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn term(tool: &Running) {
    let sent = Command::new("kill")
        .args(["-TERM", &tool.id().to_string()])
        .status()
        .expect("kill starts");
    assert!(sent.success());
}

fn out(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn err(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// The lines in an order of their own: two threads print in any.
fn sorted(text: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = text.lines().collect();
    lines.sort_unstable();
    lines
}

/// An event is served while the uses of another one compute. In turns they would compute for
/// ever, since the run that makes the file would never have its turn.
#[test]
fn an_event_is_served_while_the_uses_of_another_compute() {
    let scratch = Scratch::new("meanwhile");
    let file = scratch.file(
        "rules.cotl",
        r#"action seek(n: int) {
  while not file.exists("HERE/go") { }
  return n * 2
}

on job when event.line == "a" {
  seek n each n in [1, 2, 3] parallel 3 as found
  out.print json.text(found)
}

on job when event.line == "b" {
  file.write "HERE/go" text=""
  out.print "b"
}
"#,
    );
    let place = with_while(&scratch, NO_END);
    let ended = served(&["--place", &place], &file, "echo a; sleep 0.2; echo b");
    assert_eq!(err(&ended), "");
    assert_eq!(out(&ended), "b\n[2, 4, 6]\n");
    assert_eq!(ended.status.code(), Some(0));
}

/// A run has what its uses gave and what they made for a while, and a use has what its file
/// and the files that this one uses say.
#[test]
fn a_run_has_what_its_uses_gave_and_made_for_a_while() {
    let scratch = Scratch::new("made");
    scratch.file(
        "lib.cotl",
        "let kind = \"made by\"\n\naction make(n: int) {\n  file.temp as path\n  \
         file.write path text=f\"{kind} {n} in {script.here}\"\n  return path\n}\n",
    );
    let file = scratch.file(
        "rules.cotl",
        r#"use "./lib.cotl" as lib

on job mode queue 2 {
  lib.make n each n in [1, 2] parallel 2 as paths
  for path in paths { out.print file.read(path) }
  file.write f"HERE/paths-{event.line}" text=join(paths, "\n")
  own n each n in range(6) parallel 3 as squares
  out.print json.text(squares)
}

action own(n: int) {
  return {line: script.path, square: n * n}
}
"#,
    );
    let ended = served(&[], &file, "echo a; echo b");
    assert_eq!(err(&ended), "");
    let here = scratch.0.display();
    let squares: Vec<String> = (0..6)
        .map(|n| format!("{{\"line\": \"{here}/rules.cotl\", \"square\": {}}}", n * n))
        .collect();
    let one = format!(
        "made by 1 in {here}\nmade by 2 in {here}\n[{}]\n",
        squares.join(", ")
    );
    assert_eq!(out(&ended), format!("{one}{one}"));
    for line in ["a", "b"] {
        let paths = std::fs::read_to_string(scratch.path(&format!("paths-{line}"))).unwrap();
        assert_eq!(paths.lines().count(), 2);
        for path in paths.lines() {
            assert!(!Path::new(path).exists(), "{path} is left");
        }
    }
}

/// The uses and their run have the units and the calls of the place together, and what fails
/// is the run.
#[test]
fn the_uses_of_a_run_are_held_to_the_limits_of_the_place_together() {
    let scratch = Scratch::new("limits");
    let file = scratch.file(
        "rules.cotl",
        r#"action counts(n: int) {
  let sum = 0
  for i in range(30000) { set sum += i }
  file.write f"HERE/{event_of(n)}" text=f"{sum}"
  return sum
}

fn event_of(n: int) = f"of-{n}"

on job {
  defer { out.print "put off" }
  counts n each n in range(int(event.line)) parallel 4 as sums
  out.print f"{len(sums)}"
}
"#,
    );
    // Each use takes some hundred thousand units and makes one call, and the run makes two.
    for (units, calls, lines, says) in [
        (1_000_000, 100, "3", None),
        (
            1_000_000,
            100,
            "40",
            Some("the work passed the limit of 1000000 units"),
        ),
        (100_000_000, 8, "6", None),
        (
            100_000_000,
            8,
            "12",
            Some("the run passed the limit of 8 calls"),
        ),
    ] {
        let place = with_while(&scratch, &format!(r#""units": {units}, "calls": {calls}"#));
        let ended = served(&["--place", &place], &file, &format!("echo {lines}"));
        assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
        match says {
            None => {
                assert_eq!(err(&ended), "", "{units} {calls} {lines}");
                assert_eq!(out(&ended), format!("{lines}\nput off\n"));
            }
            Some(says) => {
                assert!(err(&ended).contains(says), "{}", err(&ended));
                assert_eq!(out(&ended), "put off\n", "{units} {calls} {lines}");
            }
        }
        let made = (0..40)
            .filter(|n| std::fs::remove_file(scratch.path(&format!("of-{n}"))).is_ok())
            .count();
        assert!(made <= calls, "{made} calls, and the place has {calls}");
    }
}

/// A restart ends the uses with their run: each does its deferred steps, and those of the run
/// come after them. The next run has uses of its own, on threads that did those before.
#[test]
fn a_restart_ends_the_uses_with_their_deferred_steps_before_those_of_the_run() {
    let scratch = Scratch::new("restart");
    let long = own_time(1);
    let file = scratch.file(
        "rules.cotl",
        &r#"on job mode restart {
  defer { out.print f"run {event.line} over" }
  stays n line=event.line each n in [1, 2, 3] parallel 2 as gave
  out.print f"{event.line}: {json.text(gave)}"
}

action stays(n: int, line: text) {
  defer { out.print f"use {n} of {line} over" }
  file.write f"HERE/{line}-{n}" text=""
  if line == "a" { proc.run ["sleep", "LONG"] }
  return n
}
"#
        .replace("LONG", &long),
    );
    let source = format!(
        "echo a; while [ ! -e {0}/a-1 ] || [ ! -e {0}/a-2 ]; do sleep 0.02; done; echo b",
        scratch.0.display()
    );
    let ended = served(&[], &file, &source);
    assert_eq!(err(&ended), "");
    let said = out(&ended);
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(lines.len(), 8, "{said}");
    assert_eq!(
        sorted(&lines[..2].join("\n")),
        ["use 1 of a over", "use 2 of a over"],
        "the third has not begun, and is not done"
    );
    assert_eq!(lines[2], "run a over");
    assert_eq!(lines[6..], ["b: [1, 2, 3]", "run b over"]);
    assert_eq!(running_as(&format!("sleep {long}")), "");
}

/// Runs that are ended one after another while threads come from one use to the next: no
/// thread takes the end of one use for that of the next.
#[test]
fn many_restarts_end_no_use_of_a_later_run() {
    let scratch = Scratch::new("many");
    let file = scratch.file(
        "rules.cotl",
        r#"on job mode restart {
  works n each n in range(12) parallel 4 as gave
  out.print f"{event.line}: {json.text(gave)}"
}

action works(n: int) {
  let sum = 0
  for i in range(n * 40) { set sum += 1 }
  return sum
}
"#,
    );
    let source = "i=0; while [ $i -lt 400 ]; do echo $i; i=$((i+1)); [ $((i % 7)) = 0 ] && sleep 0.002; done; sleep 0.3; echo last";
    let ended = served(&[], &file, source);
    assert_eq!(err(&ended), "");
    assert_eq!(ended.status.code(), Some(0));
    let gave = "[0, 40, 80, 120, 160, 200, 240, 280, 320, 360, 400, 440]";
    let said = out(&ended);
    assert!(said.lines().all(|line| line.ends_with(gave)), "{said}");
    assert_eq!(said.lines().last(), Some(&*format!("last: {gave}")));
}

/// More uses than the host has threads: those that wait for one end with their runs as well,
/// and none of them begins.
#[test]
fn uses_that_wait_for_a_thread_end_with_their_runs() {
    let scratch = Scratch::new("waiting");
    let long = own_time(9);
    let file = scratch.file(
        "rules.cotl",
        &r#"on job mode parallel 2 {
  defer { out.print "run over" }
  sleeps n each n in range(40) parallel 40
}

action sleeps(n: int) {
  defer { out.print "use over" }
  out.print "use begins"
  proc.run ["sleep", "LONG"]
}
"#
        .replace("LONG", &long),
    );
    let mut tool = host(&[], &file, "echo a; echo b; exec sleep 100");
    let mut output = Printed::of(tool.stdout.take().expect("its output"));
    // So many threads the host has for all its runs.
    for _ in 0..64 {
        assert_eq!(output.line(), "use begins\n");
    }
    let first = Instant::now();
    term(&tool);
    let mut over = [0, 0];
    for _ in 0..66 {
        match &*output.line() {
            "use over\n" => over[0] += 1,
            "run over\n" => over[1] += 1,
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(over, [64, 2]);
    let ended = tool.ended_within(Duration::from_secs(60));
    assert_eq!(err(&ended), "");
    assert!(first.elapsed() < Duration::from_secs(12), "{first:?}");
}

/// Each use is one of the file whose rule asked for it.
#[test]
fn a_use_is_one_of_the_file_of_its_rule() {
    let scratch = Scratch::new("files");
    let of = |name: &str| {
        let text = format!(
            "on job {{\n  says n each n in [1, 2] parallel 2 as all\n  out.print join(all, \" \")\n}}\n\naction says(n: int) {{\n  return f\"{name} {{n}}\"\n}}\n"
        );
        scratch.file(&format!("{name}.cotl"), &text)
    };
    let (one, other) = (of("one"), of("other"));
    let ended = served(&[&one], &other, "echo a");
    assert_eq!(err(&ended), "");
    assert_eq!(sorted(&out(&ended)), ["one 1 one 2", "other 1 other 2"]);
}

/// A host that records keeps what the uses read as well, so they take turns in their run: what
/// is played later does not read it again.
#[test]
fn a_recording_has_what_the_uses_read() {
    let scratch = Scratch::new("recorded");
    let (read, recorded) = (scratch.file("read", "was there"), scratch.path("recorded"));
    let file = scratch.file(
        "rules.cotl",
        r#"on job {
  reads n each n in [1, 2] parallel 2 as all
  out.print join(all, "; ")
}

action reads(n: int) {
  return f"{n} {file.read("HERE/read")}"
}
"#,
    );
    let ended = served(&["--record", &recorded], &file, "echo a");
    assert_eq!(err(&ended), "");
    assert_eq!(out(&ended), "1 was there; 2 was there\n");
    std::fs::remove_file(read).expect("the file goes");
    let played = common::command(env!("CARGO_BIN_EXE_cotl"))
        .args(["try", "--place", "serve", "--lines", "job"])
        .args(["--events", &recorded, &file])
        .output()
        .expect("cotl starts");
    assert_eq!(err(&played), "");
    let says = "out.print \"1 was there; 2 was there\"";
    assert!(out(&played).contains(says), "{}", out(&played));
}

const STAYS: &str = r#"on job {
  defer { out.print "run over" }
  out.print "begins"
  stays n each n in [1, 2] parallel 2
  out.print "never"
}

action stays(n: int) {
  defer { out.print f"use {n} over" }
  file.write f"HERE/{n}" text=""
  if n == 1 { proc.run ["sleep", "LONG"] }
  while true { }
}
"#;

/// At a signal each use ends as the run does, the one that waits for a program and the one
/// that computes, and the deferred steps of both are done before those of the run.
#[test]
fn at_a_signal_the_uses_end_with_their_runs() {
    let scratch = Scratch::new("signal");
    let (long, source) = (own_time(2), own_time(3));
    let place = with_while(&scratch, NO_END);
    let file = scratch.file("rules.cotl", &STAYS.replace("LONG", &long));
    let tool = host(
        &["--place", &place],
        &file,
        &format!("echo go; exec sleep {source}"),
    );
    for n in ["1", "2"] {
        is_there(&scratch.path(n));
    }
    term(&tool);
    let first = Instant::now();
    let ended = tool.ended_within(Duration::from_secs(60));
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(err(&ended), "");
    let said = out(&ended);
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(
        sorted(&lines[..lines.len() - 1].join("\n")),
        ["begins", "use 1 over", "use 2 over"]
    );
    assert_eq!(lines.last(), Some(&"run over"));
    assert!(first.elapsed() < Duration::from_secs(4));
    assert_eq!(running_as(&format!("sleep ({long}|{source})")), "");
}

/// A second signal ends the deferred steps of a use at once, with their programs and with what
/// the use made for a while.
#[test]
fn a_second_signal_ends_the_deferred_steps_of_a_use_at_once() {
    let scratch = Scratch::new("second");
    let (long, source) = (own_time(4), own_time(5));
    let file = scratch.file(
        "rules.cotl",
        &r#"on job {
  defer { out.print "never" }
  stays n each n in [1, 2] parallel 2
}

action stays(n: int) {
  file.temp as path
  defer {
    file.write f"HERE/{n}" text=path
    proc.run ["sleep", "LONG"]
  }
  file.write f"HERE/begun-{n}" text=""
  wait_for n
}

action wait_for(n: int) {
  proc.run ["sleep", "LONG"]
}
"#
        .replace("LONG", &long),
    );
    let tool = host(&[], &file, &format!("echo go; exec sleep {source}"));
    for n in ["begun-1", "begun-2"] {
        is_there(&scratch.path(n));
    }
    term(&tool);
    for n in ["1", "2"] {
        is_there(&scratch.path(n));
    }
    // The host has taken the first signal by then.
    std::thread::sleep(Duration::from_millis(100));
    term(&tool);
    let second = Instant::now();
    let ended = tool.ended_within(Duration::from_secs(60));
    assert_eq!(ended.status.code(), Some(128 + 15), "{}", err(&ended));
    assert_eq!(out(&ended), "");
    assert!(second.elapsed() < Duration::from_secs(4));
    assert_eq!(running_as(&format!("sleep ({long}|{source})")), "");
    for n in ["1", "2"] {
        let path = std::fs::read_to_string(scratch.path(n)).unwrap();
        assert!(!Path::new(&path).exists(), "{path} is left");
    }
}

/// The deferred steps of a use hold the host as long as those of a run do, and no longer.
#[test]
fn deferred_steps_of_a_use_that_do_not_end_hold_the_host_for_a_time_and_no_longer() {
    let scratch = Scratch::new("no-end");
    let long = own_time(6);
    let file = scratch.file(
        "rules.cotl",
        &r#"on job {
  defer { out.print "never" }
  stays n each n in [1, 2] parallel 2
}

action stays(n: int) {
  file.temp as path
  file.write f"HERE/{n}" text=path
  defer { proc.run ["sleep", "LONG"] }
}
"#
        .replace("LONG", &long),
    );
    let tool = host(&[], &file, "echo go; exec sleep 100");
    for n in ["1", "2"] {
        is_there(&scratch.path(n));
    }
    term(&tool);
    let first = Instant::now();
    let ended = tool.ended_within(Duration::from_secs(60));
    let took = first.elapsed();
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(out(&ended), "");
    assert!((14..25).contains(&took.as_secs()), "{took:?}");
    assert_eq!(running_as(&format!("sleep {long}")), "");
    for n in ["1", "2"] {
        let path = std::fs::read_to_string(scratch.path(n)).unwrap();
        assert!(!Path::new(&path).exists(), "{path} is left");
    }
}

/// Where what read the output of the host has gone, and a use is the first to find it, the
/// host ends as PIPE would end it, with the deferred steps of the uses and of the run.
#[test]
fn the_host_ends_where_a_use_prints_to_nobody() {
    let scratch = Scratch::new("pipe");
    let long = own_time(7);
    let file = scratch.file(
        "rules.cotl",
        r#"on job {
  defer { file.write "HERE/run" text="over" }
  out.print "begins"
  prints n each n in [1, 2] parallel 2
  file.write "HERE/never" text=""
}

action prints(n: int) {
  defer { file.write f"HERE/use-{n}" text="over" }
  file.write f"HERE/begun-{n}" text=""
  proc.run ["sh", "-c", "while [ ! -e HERE/gone ]; do sleep 0.02; done"]
  if n == 1 { out.print "again" }
  while n == 2 { proc.run ["sleep", "0.05"] }
}
"#,
    );
    let (reads, writes) = std::io::pipe().expect("a pipe");
    let tool = common::command(env!("CARGO_BIN_EXE_cotl"))
        .args(["serve", "--place", &with_while(&scratch, NO_END), &file])
        .args(["--lines", "job", "--", "sh", "-c"])
        .arg(format!("echo a; exec sleep {long}"))
        .stdin(Stdio::null())
        .stdout(writes.try_clone().expect("the end a second time"))
        .stderr(Stdio::piped())
        .started();
    let mut output = Printed::of(reads);
    assert_eq!(output.line(), "begins\n");
    drop(output);
    assert!(nothing_reads(&writes), "something reads what it prints");
    // One that has not begun has no deferred steps.
    is_there(&scratch.path("begun-1"));
    is_there(&scratch.path("begun-2"));
    scratch.file("gone", "");
    let ended = tool.ended_within(Duration::from_secs(60));
    assert_eq!(ended.status.code(), Some(128 + 13), "{}", err(&ended));
    assert_eq!(err(&ended), "");
    for over in ["run", "use-1", "use-2"] {
        assert!(Path::new(&scratch.path(over)).exists(), "{over}");
    }
    assert!(!Path::new(&scratch.path("never")).exists());
    assert_eq!(running_as(&format!("sleep {long}")), "");
}

/// What a run set of the kept values before its uses is in the folder when they begin, and a
/// run that holds what a use made for a while does not stand in the folder where it waits.
#[test]
fn what_is_kept_is_in_the_folder_before_a_use_begins() {
    let scratch = Scratch::new("kept");
    let state = scratch.path("state");
    let long = own_time(8);
    let file = scratch.file(
        "rules.cotl",
        r#"keep seen = ""

on job {
  defer { out.print "put off" }
  set seen = f"line {event.line}"
  looks n each n in [1] parallel 2 as found
  out.print f"{found[0]}"
  file.write "HERE/waits" text=""
  wait 1h
}

action looks(n: int) {
  file.temp as path
  proc.read ["sh", "-c", "grep -rl 'line a' HERE/state | wc -l | tr -d ' '"] as many
  return trim(many)
}
"#,
    );
    let tool = host(
        &["--state", &state],
        &file,
        &format!("echo a; exec sleep {long}"),
    );
    is_there(&scratch.path("waits"));
    std::thread::sleep(Duration::from_millis(100));
    term(&tool);
    let ended = tool.ended_within(Duration::from_secs(60));
    assert_eq!(err(&ended), "");
    assert_eq!(out(&ended), "1\nput off\n");
}

/// That is so too where another run computes for long in the same turn of the host.
#[test]
fn what_is_kept_is_in_the_folder_though_another_run_computes() {
    let scratch = Scratch::new("kept-first");
    let state = scratch.path("state");
    let file = scratch.file(
        "rules.cotl",
        r#"keep seen = ""

on job {
  set seen = f"line {event.line}"
  looks n each n in [1] parallel 2 as found
  out.print f"{found[0]}"
}

on job {
  let sum = 0
  for i in range(1000) {
    for j in range(2000) { set sum += j }
  }
  out.print f"{sum}"
}

action looks(n: int) {
  proc.read ["sh", "-c", "grep -rl 'line a' HERE/state | wc -l | tr -d ' '"] as many
  return trim(many)
}
"#,
    );
    let ended = served(&["--state", &state], &file, "echo a");
    assert_eq!(err(&ended), "");
    assert_eq!(sorted(&out(&ended)), ["1", "1999000000"]);
}

/// A use of a file that is read with the pack of a source has that pack, and one that asks the
/// source for something takes turns in its run.
#[test]
fn a_host_with_the_pack_of_a_source_does_uses_apart() {
    let scratch = Scratch::new("pack");
    let pack = scratch.file(
        "pack.json",
        r#"{"pack": "desk", "version": 1,
            "actions": [{"name": "desk.twice", "main": "n", "gives": {"type": "integer"},
              "params": {"type": "object", "properties": {"n": {"type": "integer"}}, "required": ["n"]}}],
            "events": [{"name": "desk.job", "fields": {"type": "object"},
              "answers": [{"name": "done", "main": "text",
                "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}],
              "combine": "first"}]}"#,
    );
    let file = scratch.file(
        "rules.cotl",
        r#"on desk.job {
  asks n each n in [1, 2, 3] parallel 3 as asked
  seeks n each n in [1, 2, 3] parallel 3 as found
  return done(json.text([asked, found]))
}

action asks(n: int) {
  desk.twice n as twice
  return twice
}

action seeks(n: int) {
  while not file.exists("HERE/go") { }
  return n
}
"#,
    );
    // The source answers each call, and makes the file that the uses look for once it was
    // asked for the last of them.
    let source = r#"echo '{"kind": "hello", "protocol": 0, "pack": "desk", "version": 1}'
echo '{"kind": "event", "event": 1, "name": "desk.job", "fields": {}}'
while read -r line; do
  case $line in
    *'"kind": "call"'*)
      call=${line#*\"call\": } n=${line#*\"n\": }
      call=${call%%[,\}]*} n=${n%%[,\}]*}
      echo "{\"kind\": \"done\", \"call\": $call, \"gives\": $((n * 2))}"
      [ "$n" = 3 ] && { sleep 0.2; : > HERE/go; };;
    *'"kind": "answer"'*) printf '%s\n' "$line" > HERE/answer; exit 0;;
  esac
done"#
        .replace("HERE", scratch.0.to_str().unwrap());
    let ended = common::command(env!("CARGO_BIN_EXE_cotl"))
        .args(["serve", "--place", &with_while(&scratch, NO_END)])
        .args(["--pack", &pack, &file, "--", "sh", "-c", &source])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .started()
        .ended_within(Duration::from_secs(60));
    assert_eq!(err(&ended), "");
    let answer = std::fs::read_to_string(scratch.path("answer")).expect("the answer");
    assert!(answer.contains("[[2, 4, 6], [1, 2, 3]]"), "{answer}");
}

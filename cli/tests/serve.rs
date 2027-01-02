//! `cotl serve`, the host of rules (RFC 0019), with a plain source: the lines of a
//! program as events, the clock, the `mode` of a rule, a run that fails, and how the
//! host ends.

use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

mod common;

use common::{Printed, Running, Starts, nothing_reads, own_time, running_as};

/// A folder of one test, which is removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let folder = common::temp_dir().join(format!("cotl-serve-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("the folder is made");
        Self(folder)
    }

    fn file(&self, name: &str, text: &str) -> String {
        let path = self.0.join(name);
        std::fs::write(&path, text).expect("the file is written");
        path.to_str().expect("a path of UTF-8").to_owned()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn cotl() -> Command {
    common::command(env!("CARGO_BIN_EXE_cotl"))
}

/// The host with its words, to its end.
fn served(words: &[&str]) -> Output {
    cotl().arg("serve").args(words).ended()
}

/// The host on a file of rules, with a shell as its source, to its end.
fn with_source(file: &str, lines: &str, source: &str) -> Output {
    served(&[file, "--lines", lines, "--", "sh", "-c", source])
}

/// The host on a file of rules, with a shell as its source, to its end. A host
/// that has not ended after this while is killed, and the test fails: a run that
/// a rule with `restart` ends has no time after which it is let go.
fn with_source_within(file: &str, lines: &str, source: &str, within: Duration) -> Output {
    cotl()
        .arg("serve")
        .args([file, "--lines", lines, "--", "sh", "-c", source])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .started()
        .ended_within(within)
}

/// Starts the host and sends it TERM at each of the times, counted from when it takes
/// signals. What is given back is how it ended, and how long that took from then.
fn signalled(words: &[&str], at: &[u64]) -> (Output, Duration) {
    let tool = cotl()
        .arg("serve")
        .args(words)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .started();
    common::takes_signals(tool.id());
    let began = Instant::now();
    for millis in at {
        let left = Duration::from_millis(*millis).saturating_sub(began.elapsed());
        std::thread::sleep(left);
        let sent = Command::new("kill")
            .args(["-TERM", &tool.id().to_string()])
            .status()
            .expect("kill starts");
        assert!(sent.success());
    }
    let ended = tool.ended();
    (ended, began.elapsed())
}

/// The host on a file of rules, with a source that prints `a` and stays, once the
/// first line that the host prints is read and nothing reads what it prints any
/// more. The test makes the pipe itself, and looks with the end that is written
/// into: a host that wrote while something read still would find nothing.
fn read_no_more(file: &str, long: &str) -> Running {
    let (reads, writes) = std::io::pipe().expect("a pipe");
    let tool = cotl()
        .args(["serve", file, "--lines", "job", "--", "sh", "-c"])
        .arg(format!("echo a; exec sleep {long}"))
        .stdin(Stdio::null())
        .stdout(writes.try_clone().expect("the end a second time"))
        .stderr(Stdio::piped())
        .started();
    let mut output = Printed::of(reads);
    assert_eq!(output.line(), "line a\n");
    drop(output);
    assert!(
        nothing_reads(&writes),
        "something reads what the host prints"
    );
    tool
}

fn out(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn err(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn each_line_of_a_plain_source_is_an_event() {
    let scratch = Scratch::new("lines");
    let file = scratch.file(
        "journal.cotl",
        r#"on journal when (event.PRIORITY ?? "9") in ["0", "1", "2", "3"] {
  out.print f"error: {event.MESSAGE}"
}

on journal when (event.line ?? none) != none {
  out.print f"plain: {event.line}"
}
"#,
    );
    // A line that is an object of JSON is the fields of the event, and any other
    // line is the field `line`: also one that only looks like JSON.
    let source = r#"printf '%s\n' '{"PRIORITY": "3", "MESSAGE": "disk full"}' '{"PRIORITY": "6", "MESSAGE": "fine"}' 'not json' '{"PRIORITY": ' '[1, 2]' '{"PRIORITY": "1", "MESSAGE": "on fire"}'; printf 'the last line has no end'"#;
    let ended = with_source(&file, "journal", source);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(
        out(&ended),
        "error: disk full\nplain: not json\nplain: {\"PRIORITY\": \nplain: [1, 2]\nerror: on fire\nplain: the last line has no end\n"
    );
    assert_eq!(err(&ended), "");

    // With --trace, each rule is told when a run of it begins, and each call
    // before it is done.
    let ended = served(&[
        "--trace", &file, "--lines", "journal", "--", "printf", "%s\\n", "plain",
    ]);
    assert_eq!(ended.status.code(), Some(0));
    let told = err(&ended);
    let lines: Vec<&str> = told
        .lines()
        .map(|line| {
            line.rsplit_once("journal.cotl:")
                .map_or(line, |(_, rest)| rest)
        })
        .collect();
    assert_eq!(lines, ["5: on journal", "6: out.print \"plain: plain\""]);
}

#[test]
fn a_condition_that_fails_does_not_hold_and_is_told_once() {
    let scratch = Scratch::new("condition");
    let file = scratch.file(
        "rules.cotl",
        "on line when event.level > 2 {\n  out.print \"high\"\n}\n",
    );
    let source = r#"printf '%s\n' '{"level": 3}' 'a' 'b' 'c' '{"level": 5}'"#;
    let ended = with_source(&file, "line", source);
    assert_eq!(ended.status.code(), Some(0));
    assert_eq!(out(&ended), "high\nhigh\n");
    // Three lines without the field: the rule is not set off, and the host says so
    // once for the rule and the code.
    let told = err(&ended);
    assert_eq!(told.lines().count(), 1, "{told}");
    assert!(
        told.ends_with("rules.cotl:1: failed: not_there: the record has no field `level`\n"),
        "{told}"
    );
}

#[test]
fn a_rule_that_is_set_off_while_it_runs_does_what_its_mode_says() {
    let scratch = Scratch::new("modes");
    // Five lines come at once, and each run takes a while. The output of the source
    // ends there: the runs that go on and those that wait their turn are done. The `printf`
    // that a shell has in itself may write each line by itself.
    let source = "env printf '%s\\n' 1 2 3 4 5";
    let rule = |mode: &str| {
        format!(
            "on job {mode} {{\n  defer {{ out.print f\"after {{event.line}}\" }}\n  out.print f\"begins {{event.line}}\"\n  proc.run [\"sleep\", \"0.3\"]\n  out.print f\"done {{event.line}}\"\n}}\n"
        )
    };
    let lines = |mode: &str| {
        let file = scratch.file("modes.cotl", &rule(mode));
        let ended = with_source(&file, "job", source);
        assert_eq!(ended.status.code(), Some(0), "{mode}: {}", err(&ended));
        assert_eq!(err(&ended), "", "{mode}");
        out(&ended)
    };
    let one = |n: u32| format!("begins {n}\ndone {n}\nafter {n}\n");

    // Without a mode, and with `single`, what comes while the run goes on sets
    // nothing off.
    assert_eq!(lines(""), one(1));
    assert_eq!(lines("mode single"), one(1));
    // With `queue`, so many wait their turn, and what comes past that is passed
    // over.
    assert_eq!(lines("mode queue 2"), [one(1), one(2), one(3)].concat());
    // With `parallel`, so many go on beside one another: both begin before
    // either is done. Which of the two is done first is the machine's to say,
    // since both wait as long, and each has its deferred step directly after it.
    let beside = lines("mode parallel 2");
    let beside: Vec<&str> = beside.lines().collect();
    assert_eq!(beside[..2], ["begins 1", "begins 2"], "{beside:?}");
    let ends = [
        ["done 1", "after 1", "done 2", "after 2"],
        ["done 2", "after 2", "done 1", "after 1"],
    ];
    assert!(ends.iter().any(|end| beside[2..] == end[..]), "{beside:?}");
    // With `restart`, the run that goes on is ended, with its deferred steps, and
    // the last event that came has the next run.
    assert_eq!(
        lines("mode restart"),
        format!("begins 1\nafter 1\n{}", one(5))
    );
}

#[test]
fn a_run_that_fails_is_told_and_ends_no_other() {
    let scratch = Scratch::new("fails");
    let file = scratch.file(
        "rules.cotl",
        r#"on job mode queue 5 {
  proc.run ["sh", "-c", "exit \"$1\"", "sh", event.line]
  out.print f"done {event.line}"
}
"#,
    );
    let ended = with_source(&file, "job", "printf '%s\\n' 0 3 0");
    assert_eq!(ended.status.code(), Some(0));
    assert_eq!(out(&ended), "done 0\ndone 0\n");
    let told = err(&ended);
    assert!(
        told.ends_with("rules.cotl:2: failed: exit: sh ended with status 3\n"),
        "{told}"
    );
    assert_eq!(told.lines().count(), 1, "{told}");
}

#[test]
fn the_clock_sets_rules_off_while_the_host_serves() {
    let scratch = Scratch::new("clock");
    let file = scratch.file(
        "clock.cotl",
        "on clock.tick 100ms {\n  out.print kind(event.time)\n}\n\non clock.at \"03:07\" {\n  out.print \"night\"\n}\n",
    );
    // The host serves for as long as the output of its source goes on.
    // On a busy machine that is longer than the source sleeps, and there is one tick
    // more for each 100 ms.
    let began = Instant::now();
    let ended = with_source(&file, "nothing", "sleep 0.75");
    let most = began.elapsed().as_millis() as usize / 100;
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    let ticks = out(&ended).lines().filter(|line| *line == "time").count();
    assert!((5..=most).contains(&ticks), "{ticks} ticks of {most}");

    // The clock alone, until a signal asks the host to end: its status is 0.
    let began = Instant::now();
    let (ended, took) = signalled(&[&file], &[450]);
    // The clock goes on before the host takes a signal, and on a busy machine the signal
    // comes later: there is one tick more for each 100 ms.
    let most = began.elapsed().as_millis() as usize / 100;
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    let ticks = out(&ended).lines().count();
    assert!((3..=most).contains(&ticks), "{ticks} ticks of {most}");
    assert!(took < Duration::from_secs(3), "{took:?}");

    // What the clock is asked for is looked at before anything is started.
    for (asked, said) in [
        (
            "clock.tick 0s",
            "`clock.tick` is asked for a duration of more than nothing",
        ),
        (
            "clock.at \"25:00\"",
            "`clock.at` is asked for a time of day",
        ),
        ("clock.at \"8:30\"", "`clock.at` is asked for a time of day"),
    ] {
        let file = scratch.file(
            "wrong.cotl",
            &format!("on {asked} {{\n  out.print \"x\"\n}}\n"),
        );
        let ended = served(&[&file]);
        assert_eq!(ended.status.code(), Some(2), "{asked}");
        assert!(err(&ended).contains(said), "{asked}: {}", err(&ended));
    }
}

#[test]
fn a_time_is_shown_in_the_zone_of_the_system() {
    let scratch = Scratch::new("zone");
    let file = scratch.file(
        "zone.cotl",
        r#"on job mode queue when time.parse(event.at).hour != 1 {
  let at = time.parse(event.at)
  out.print f"{time.text(at)} = {at}, hour {at.hour} of day {at.day}"
}
"#,
    );
    let lines = r#"echo '{"at": "2026-12-02T01:30:00Z"}'; echo '{"at": "2026-07-01T22:30:00Z"}'"#;
    let zoned = |zone: &str| {
        let ended = cotl()
            .args(["serve", &file, "--lines", "job", "--", "sh", "-c", lines])
            .env("TZ", zone)
            .ended();
        assert_eq!(ended.status.code(), Some(0), "{zone}: {}", err(&ended));
        out(&ended)
    };
    // Eight hours ahead of UTC all the year: the fields and the text of a time are
    // those of the wall, and the condition of a rule reads them so as well.
    assert_eq!(
        zoned("CST-8"),
        "2026-12-02T09:30:00+08:00 = 2026-12-02T09:30:00+08:00, hour 9 of day 2\n\
         2026-07-02T06:30:00+08:00 = 2026-07-02T06:30:00+08:00, hour 6 of day 2\n"
    );
    // A zone with a time of summer: each moment has the distance of its own day.
    assert_eq!(
        zoned("CET-1CEST,M3.5.0,M10.5.0/3"),
        "2026-12-02T02:30:00+01:00 = 2026-12-02T02:30:00+01:00, hour 2 of day 2\n\
         2026-07-02T00:30:00+02:00 = 2026-07-02T00:30:00+02:00, hour 0 of day 2\n"
    );
    // In UTC a time is written with `Z`, and the first event is of the hour that
    // the condition passes over.
    assert_eq!(
        zoned("UTC0"),
        "2026-07-01T22:30:00Z = 2026-07-01T22:30:00Z, hour 22 of day 1\n"
    );

    // What is worked out is in UTC in every zone, so that it is the same on every
    // machine: there the first event sets the rule off nowhere.
    let tried = |zone: &str, at: &str| {
        cotl()
            .args(["try", &format!("{file}:1"), "--lines", "job", "--event"])
            .arg(format!(r#"{{"at": "{at}"}}"#))
            .env("TZ", zone)
            .ended()
    };
    for zone in ["CST-8", "UTC0"] {
        let first = tried(zone, "2026-12-02T01:30:00Z");
        assert_eq!(first.status.code(), Some(1), "{zone}: {}", err(&first));
        assert_eq!(
            out(&first),
            "on job: not set off\nwhen time.parse(event.at).hour != 1\nused 9 of 10,000,000 units\n",
            "{zone}"
        );
        let second = tried(zone, "2026-07-01T22:30:00Z");
        assert_eq!(second.status.code(), Some(0), "{zone}: {}", err(&second));
        assert!(
            out(&second).contains("2026-07-01T22:30:00Z, hour 22 of day 1"),
            "{zone}: {}",
            out(&second)
        );
    }
}

#[test]
fn held_and_every_wait_while_other_runs_go_on() {
    let scratch = Scratch::new("held");
    let file = scratch.file(
        "rules.cotl",
        r#"fn flagged() = file.exists(path.join([script.dir, "flag"]))

# The condition holds for the time of `held`: the steps are done once.
on job held 300ms when flagged() {
  out.print "held"
}

# It stops holding before this time has passed: nothing is done.
on job held 5s when flagged() {
  out.print "never"
}

# The steps are done again for as long as it holds.
on job every 200ms when flagged() {
  out.print "again"
}
"#,
    );
    let flag = scratch.0.join("flag");
    let source = format!(
        "touch {0}; echo go; sleep 0.9; rm {0}; sleep 0.7",
        flag.display()
    );
    let began = Instant::now();
    let ended = with_source(&file, "job", &source);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(err(&ended), "");
    let said = out(&ended);
    let count = |word: &str| said.lines().filter(|line| *line == word).count();
    assert_eq!(count("held"), 1, "{said}");
    assert_eq!(count("never"), 0, "{said}");
    // At 0 ms and each 200 ms after it, until the flag went at 900 ms.
    assert!((4..=6).contains(&count("again")), "{said}");
    assert!(said.starts_with("again\nagain\nheld\n"), "{said}");
    // Every run had ended by itself when the source ended: the host waited for none.
    assert!(began.elapsed() < Duration::from_secs(4));
}

/// This host is told of no change of a file, and looks again by itself.
#[test]
fn a_wait_for_something_that_comes_to_hold_ends_soon_after() {
    let scratch = Scratch::new("until");
    let file = scratch.file(
        "rules.cotl",
        r#"on job {
  wait until file.exists(path.join([script.dir, "flag"])) up to 20s
  out.print "there"
}
"#,
    );
    let flag = scratch.0.join("flag");
    let source = format!("echo go; sleep 0.4; touch {}; sleep 0.8", flag.display());
    let ended = with_source(&file, "job", &source);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(out(&ended), "there\n");
}

#[test]
fn at_a_signal_the_host_ends_its_runs_and_its_source() {
    let scratch = Scratch::new("signal");
    let (of_step, of_source) = (own_time(30), own_time(31));
    let file = scratch.file(
        "rules.cotl",
        &r#"on job {
  defer { out.print "put off" }
  out.print "begins"
  proc.run ["sleep", "STEP"]
  out.print "never"
}
"#
        .replace("STEP", &of_step),
    );
    // The source writes one line and stays, as a program that follows something.
    let source = format!("echo go; exec sleep {of_source}");
    let words = [
        file.as_str(),
        "--lines",
        "job",
        "--",
        "sh",
        "-c",
        source.as_str(),
    ];
    let (ended, took) = signalled(&words, &[500]);
    // The host did what it was asked: its status is 0, the deferred steps of the run
    // are done, and neither the program of the step nor the source is left.
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(out(&ended), "begins\nput off\n");
    assert_eq!(err(&ended), "");
    assert!(took < Duration::from_secs(4), "{took:?}");
    assert_eq!(running_as(&format!("sleep ({of_step}|{of_source})")), "");
}

/// Starts the host, and sends it TERM a little after this file is there. What is
/// given back is how it ended, and how long that took from the signal.
fn signalled_once_there(words: &[&str], there: &std::path::Path) -> (Output, Duration) {
    let mut tool = cotl()
        .arg("serve")
        .args(words)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .started();
    let began = Instant::now();
    while !there.exists() {
        if began.elapsed() > Duration::from_secs(30) {
            let _ = tool.kill();
            panic!("no run came to write {there:?}");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    std::thread::sleep(Duration::from_millis(100));
    let sent = Command::new("kill")
        .args(["-TERM", &tool.id().to_string()])
        .status()
        .expect("kill starts");
    assert!(sent.success());
    let first = Instant::now();
    let ended = tool.ended();
    (ended, first.elapsed())
}

/// The deferred steps of a run that `restart` ends come after the program of its step,
/// also where that takes its time to end.
#[test]
fn a_deferred_step_comes_once_the_program_that_was_given_up_has_ended() {
    let scratch = Scratch::new("in-order");
    let (began, log) = (scratch.0.join("began"), scratch.0.join("log"));
    let (began, log) = (began.display(), log.display());
    let program = format!(
        "if [ -e {began} ]; then exit 0; fi; \
         trap 'sleep 0.3; echo last >> {log}; exit 0' TERM; touch {began}; \
         while :; do sleep 0.02; done"
    );
    let file = scratch.file(
        "rules.cotl",
        &format!(
            r#"on job mode restart {{
  defer {{ proc.run ["sh", "-c", "echo put off >> {log}"] }}
  proc.run ["sh", "-c", "{program}"]
}}
"#
        ),
    );
    let source = format!("echo go; until [ -e {began} ]; do sleep 0.02; done; echo go");
    let ended = with_source(&file, "job", &source);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    let log = std::fs::read_to_string(scratch.0.join("log")).expect("the log is there");
    assert_eq!(log, "last\nput off\nput off\n");
}

/// A program that `restart` gave up has five seconds to end. One that does not is killed,
/// and the deferred steps and the next run come then.
#[test]
fn a_program_that_was_given_up_and_does_not_end_is_killed() {
    let scratch = Scratch::new("killed");
    let file = scratch.file(
        "rules.cotl",
        r#"on job mode restart {
  defer { out.print f"put off {event.line}" }
  if event.line == "a" {
    proc.run ["sh", "-c", "trap '' TERM; echo deaf; while :; do sleep 0.05; done"] output="show"
  }
  out.print "the next"
}
"#,
    );
    let began = Instant::now();
    let source = "echo a; sleep 0.5; echo b; sleep 6";
    let ended = with_source_within(&file, "job", source, Duration::from_secs(30));
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(out(&ended), "deaf\nput off a\nthe next\nput off b\n");
    assert!(began.elapsed() >= Duration::from_secs(5));
}

/// The deferred steps have fifteen seconds at a signal, and the host ends then whatever
/// they do.
#[test]
fn deferred_steps_that_do_not_end_hold_the_host_for_a_time_and_no_longer() {
    let scratch = Scratch::new("no-end");
    let began = scratch.0.join("began");
    let long = own_time(75);
    let file = scratch.file(
        "rules.cotl",
        &format!(
            r#"on job {{
  defer {{ out.print "outer" }}
  defer {{
    proc.run ["sleep", "{long}"]
    out.print "after it"
  }}
  file.write "{}" text=""
  wait 1h
}}
"#,
            began.display()
        ),
    );
    let source = "echo go; exec sleep 60";
    let words = [&file, "--lines", "job", "--", "sh", "-c", source];
    let (ended, took) = signalled_once_there(&words, &began);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(out(&ended), "");
    let seconds = took.as_secs();
    assert!((14..25).contains(&seconds), "{took:?}");
    assert_eq!(running_as(&format!("sleep {long}")), "");
}

/// And they have as long where the host ends since its source did: a run that waits for a
/// time is ended then, where nothing is kept.
#[test]
fn deferred_steps_that_do_not_end_hold_a_host_without_a_source_no_longer() {
    let scratch = Scratch::new("no-end-source");
    let long = own_time(76);
    let file = scratch.file(
        "rules.cotl",
        &format!(
            r#"on job {{
  defer {{ out.print "outer" }}
  defer {{
    proc.run ["sleep", "{long}"]
    out.print "after it"
  }}
  wait 1h
}}
"#
        ),
    );
    let began = Instant::now();
    let ended = with_source(&file, "job", "echo go");
    let took = began.elapsed();
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(out(&ended), "");
    assert!((14..25).contains(&took.as_secs()), "{took:?}");
    assert_eq!(running_as(&format!("sleep {long}")), "");
}

/// A program that `restart` gave up and that is on its way out still is told of the
/// signal as the others are: one that ends at the second does not hold the host until it
/// would be killed.
#[test]
fn a_program_that_a_restart_gave_up_is_told_of_the_signal() {
    let scratch = Scratch::new("told-twice");
    let told = scratch.0.join("told");
    let program = format!(
        "trap 'if [ -e {0} ]; then exit 0; fi; touch {0}' TERM; echo ready; while :; do sleep 0.05; done",
        told.display()
    );
    let file = scratch.file(
        "rules.cotl",
        &format!(
            r#"on job mode restart {{
  defer {{ out.print "put off" }}
  proc.run ["sh", "-c", "{program}"] output="show"
}}
"#
        ),
    );
    let source = "echo go; sleep 0.5; echo go; exec sleep 30";
    let words = [&file, "--lines", "job", "--", "sh", "-c", source];
    let (ended, took) = signalled_once_there(&words, &told);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(out(&ended), "ready\nput off\n");
    assert!(took < Duration::from_secs(3), "{took:?}");
}

#[test]
fn a_run_that_is_in_its_deferred_steps_at_a_signal_does_that_defer_to_its_end() {
    let scratch = Scratch::new("in-defer");
    let began = scratch.0.join("began");
    // The run has done its steps and is in the middle of a `defer` when the host is
    // asked to end. The program that the deferred step waits for is not sent the
    // signal, the steps after it are done, and then the other deferred steps.
    let file = scratch.file(
        "rules.cotl",
        &format!(
            r#"on job {{
  defer {{ out.print "outer" }}
  defer {{
    proc.run ["sh", "-c", "echo began > {}; sleep 1; echo cleaned"]
    out.print "after the cleaning"
  }}
  out.print "begins"
}}
"#,
            began.display()
        ),
    );
    let long = own_time(12);
    let source = format!("echo go; exec sleep {long}");
    let words = [
        file.as_str(),
        "--lines",
        "job",
        "--",
        "sh",
        "-c",
        source.as_str(),
    ];
    let (ended, took) = signalled_once_there(&words, &began);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(out(&ended), "begins\ncleaned\nafter the cleaning\nouter\n");
    assert_eq!(err(&ended), "");
    assert!(took < Duration::from_secs(5), "{took:?}");
    assert_eq!(running_as(&format!("sleep {long}")), "");
}

/// What a deferred step asked of a started program is awaited still as well, where
/// the host is asked to end: the step waits for the end of the program, and the
/// rest of its `defer` is done.
#[test]
fn a_run_that_waits_for_a_started_program_in_a_defer_at_a_signal_waits_still() {
    let scratch = Scratch::new("in-defer-wait");
    let began = scratch.0.join("began");
    let ended_file = scratch.0.join("ended");
    let file = scratch.file(
        "rules.cotl",
        &r#"on job {
  proc.start ["sh", "-c", "sleep 1.2; echo ended > \"$1\"", "sh", "ENDED"] as helper
  defer { out.print "outer" }
  defer {
    file.write "BEGAN" text="x"
    proc.wait helper
    out.print "after the wait"
  }
  out.print "begins"
}
"#
        .replace("ENDED", &ended_file.display().to_string())
        .replace("BEGAN", &began.display().to_string()),
    );
    let long = own_time(13);
    let source = format!("echo go; exec sleep {long}");
    let words = [
        file.as_str(),
        "--lines",
        "job",
        "--",
        "sh",
        "-c",
        source.as_str(),
    ];
    let (ended, took) = signalled_once_there(&words, &began);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(out(&ended), "begins\nafter the wait\nouter\n");
    assert_eq!(err(&ended), "");
    assert_eq!(std::fs::read_to_string(&ended_file).unwrap(), "ended\n");
    assert!(took < Duration::from_secs(5), "{took:?}");
    assert_eq!(running_as(&format!("sleep {long}")), "");
}

/// A rule whose `mode` is `restart` and that is set off again while its run is in
/// the middle of deferred steps: the run does that `defer` to its end, with the
/// program that its deferred step waits for, and the next run begins then.
#[test]
fn a_run_that_is_in_its_deferred_steps_at_a_restart_does_that_defer_to_its_end() {
    let scratch = Scratch::new("in-defer-restart");
    let file = scratch.file(
        "rules.cotl",
        r#"on job mode restart {
  defer {
    proc.run ["sh", "-c", "sleep 0.5; echo cleaned"]
    out.print f"after {event.line}"
  }
  out.print f"begins {event.line}"
}
"#,
    );
    let source = "echo a; sleep 0.2; echo b; sleep 1.5";
    let ended = with_source_within(&file, "job", source, Duration::from_secs(30));
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(
        out(&ended),
        "begins a\ncleaned\nafter a\nbegins b\ncleaned\nafter b\n"
    );
    assert_eq!(err(&ended), "");
}

#[test]
fn a_run_that_computes_at_a_signal_does_its_deferred_steps() {
    let scratch = Scratch::new("computes");
    // A run that computes finds the word of the signal itself, before the loop of the
    // host takes the signal, and goes into its deferred steps at once. The program
    // that such a step starts is none of what the run had asked before: it is let
    // to its end. A program that another use of the run waited for is given up.
    let (of_step, of_source) = (own_time(42), own_time(43));
    let file = scratch.file(
        "rules.cotl",
        &r#"action work(n: int) {
  if n == 1 {
    proc.run ["sleep", "STEP"]
  }
  let i = 0
  while true {
    set i += 1
  }
}

on job {
  defer {
    proc.run ["sh", "-c", "sleep 0.4; echo cleaned"]
    out.print "after the cleaning"
  }
  out.print "computes"
  work n each n in [1, 2] concurrent 2
}
"#
        .replace("STEP", &of_step),
    );
    let place = scratch.file(
        "place.json",
        r#"{"place": "computes", "level": 3, "packs": ["clock", "env", "file", "files", "proc", "out", "script"],
            "only": ["clock.*", "env", "file.*", "proc.*", "out.*"], "parallel": 8}"#,
    );
    let source = format!("echo go; exec sleep {of_source}");
    let words = [
        "--place",
        place.as_str(),
        file.as_str(),
        "--lines",
        "job",
        "--",
        "sh",
        "-c",
        source.as_str(),
    ];
    let (ended, took) = signalled(&words, &[600]);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(out(&ended), "computes\ncleaned\nafter the cleaning\n");
    assert_eq!(err(&ended), "");
    assert!(took < Duration::from_secs(4), "{took:?}");
    assert_eq!(running_as(&format!("sleep ({of_step}|{of_source})")), "");
}

/// The facts of a rule are read between two turns of the loop. Where one waits at a pipe into
/// which nobody writes, in the steps or in the condition, the signal ends the host all the same.
#[test]
fn a_signal_ends_the_host_while_a_fact_waits_at_a_pipe() {
    for (at, (condition, step)) in [("", "file.read"), ("when file.read(PIPE) == \"\" ", "len")]
        .into_iter()
        .enumerate()
    {
        for written in [true, false] {
            let scratch = Scratch::new(&format!("pipe-{at}-{written}"));
            let pipe = scratch.0.join("pipe");
            let made = Command::new("mkfifo").arg(&pipe).status();
            assert!(made.expect("mkfifo starts").success());
            let pipe = format!("{:?}", pipe.to_str().expect("a path"));
            let long = own_time(44);
            let file = scratch.file(
                "rules.cotl",
                &format!(
                    "on job {condition}{{\n  defer {{ out.print \"tidied\" }}\n  \
                     out.print {step}(PIPE)\n}}\n"
                )
                .replace("PIPE", &pipe),
            );
            let source = if written {
                format!("exec 3> {pipe}; echo go; exec sleep {long}")
            } else {
                format!("echo go; exec sleep {long}")
            };
            // The shell waits for a reader to open the pipe, so another one does first.
            let _reads = written.then(|| {
                let mut open = std::fs::File::options();
                let path = pipe.trim_matches('"');
                open.read(true).write(true).open(path).expect("the pipe")
            });
            let words = [&*file, "--lines", "job", "--", "sh", "-c", &*source];
            let (ended, took) = signalled(&words, &[700]);
            let what = format!("{condition}{step}, written {written}: {}", err(&ended));
            assert_eq!(ended.status.code(), Some(0), "{what}");
            let tidied = if condition.is_empty() { "tidied\n" } else { "" };
            assert_eq!(out(&ended), tidied, "{what}");
            assert!(took < Duration::from_secs(3), "{what} {took:?}");
            assert_eq!(running_as(&format!("sleep {long}")), "", "{what}");
        }
    }
}

#[test]
fn a_rule_that_names_an_event_twice_is_set_off_by_it_once() {
    let scratch = Scratch::new("twice");
    let file = scratch.file(
        "rules.cotl",
        r#"on job, job mode parallel 2 {
  out.print f"job {event.line}"
  proc.run ["sleep", "0.2"]
}

on clock.tick 150ms, clock.tick 150ms mode parallel 8 {
  out.print "twice named"
}

on clock.tick 150ms mode parallel 8 {
  out.print "once named"
}
"#,
    );
    // How often the clock ticks while the source runs turns on how busy the machine is.
    let ended = with_source(&file, "job", "echo a; sleep 0.4");
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    let said = out(&ended);
    let times = |line: &str| said.lines().filter(|said| *said == line).count();
    assert_eq!(times("job a"), 1, "{said}");
    assert!(times("once named") >= 1, "{said}");
    assert_eq!(times("twice named"), times("once named"), "{said}");
}

#[test]
fn a_second_signal_ends_the_host_at_once() {
    let scratch = Scratch::new("second");
    let (of_step, of_source) = (own_time(32), own_time(33));
    let file = scratch.file(
        "rules.cotl",
        &r#"on job {
  defer { proc.run ["sleep", "STEP"] }
  out.print "begins"
  wait 1h
}
"#
        .replace("STEP", &of_step),
    );
    let source = format!("echo go; exec sleep {of_source}");
    let words = [
        file.as_str(),
        "--lines",
        "job",
        "--",
        "sh",
        "-c",
        source.as_str(),
    ];
    // The first signal ends the run, whose deferred step takes long; the second
    // gives it up.
    let (ended, took) = signalled(&words, &[400, 900]);
    assert_eq!(ended.status.code(), Some(128 + 15), "{}", err(&ended));
    assert_eq!(out(&ended), "begins\n");
    assert!(took < Duration::from_secs(4), "{took:?}");
    assert_eq!(running_as(&format!("sleep ({of_step}|{of_source})")), "");
}

#[test]
fn the_host_ends_where_what_reads_its_output_has_gone() {
    let scratch = Scratch::new("pipe");
    let gone = scratch.0.join("gone");
    // The run waits for a file before it prints a second time.
    let file = scratch.file(
        "rules.cotl",
        &r#"on job {
  defer { out.print "put off" }
  out.print f"line {event.line}"
  proc.run ["sh", "-c", "while [ ! -e \"$1\" ]; do sleep 0.02; done", "sh", "GONE"]
  out.print f"again {event.line}"
}
"#
        .replace("GONE", &gone.display().to_string()),
    );
    let long = own_time(36);
    let began = Instant::now();
    // The first line is read, and then nothing reads any more.
    let tool = read_no_more(&file, &long);
    std::fs::write(&gone, "").expect("the file is written");
    // The host ends as PIPE would end it, with its runs and its source.
    let ended = tool.ended();
    assert_eq!(ended.status.code(), Some(128 + 13), "{}", err(&ended));
    assert_eq!(err(&ended), "");
    assert!(began.elapsed() < Duration::from_secs(4));
    assert_eq!(running_as(&format!("sleep {long}")), "");
}

/// Once what read the output of the host has gone, what a deferred step prints is
/// let go, and the step is done: the rest of its `defer` is done, and the host
/// ends as PIPE would end it.
#[test]
fn what_a_deferred_step_prints_to_nobody_is_let_go_and_its_defer_is_done() {
    let scratch = Scratch::new("pipe-defer");
    let long = own_time(37);
    let mark = scratch.0.join("mark");
    let gone = scratch.0.join("gone");
    // In the first file a step of the run writes to nobody, and the deferred steps
    // print after it; in the second a deferred step is the first that does.
    let rules = [
        (
            r#"on job {
  defer { file.write "MARK" text="outer" append=true }
  defer {
    out.print "cleaning"
    file.write "MARK" text="inner " append=true
  }
  out.print f"line {event.line}"
  proc.run ["sh", "-c", "while [ ! -e \"$1\" ]; do sleep 0.02; done", "sh", "GONE"]
  out.print f"again {event.line}"
}
"#,
            "inner outer",
        ),
        (
            r#"on job {
  defer { file.write "MARK" text="outer" append=true }
  defer {
    out.print "bye"
    file.write "MARK" text="inner " append=true
  }
  out.print f"line {event.line}"
  proc.run ["sh", "-c", "while [ ! -e \"$1\" ]; do sleep 0.02; done", "sh", "GONE"]
}
"#,
            "inner outer",
        ),
    ];
    for (number, (rules, marked)) in rules.into_iter().enumerate() {
        let _ = std::fs::remove_file(&mark);
        let _ = std::fs::remove_file(&gone);
        let file = scratch.file(
            "rules.cotl",
            &rules
                .replace("MARK", &mark.display().to_string())
                .replace("GONE", &gone.display().to_string()),
        );
        let began = Instant::now();
        // The first line is read, and then nothing reads any more.
        let tool = read_no_more(&file, &long);
        std::fs::write(&gone, "").expect("the file is written");
        let ended = tool.ended();
        assert_eq!(
            ended.status.code(),
            Some(128 + 13),
            "{number}: {}",
            err(&ended)
        );
        assert_eq!(err(&ended), "", "{number}");
        assert_eq!(std::fs::read_to_string(&mark).unwrap(), marked, "{number}");
        assert!(began.elapsed() < Duration::from_secs(4), "{number}");
        assert_eq!(running_as(&format!("sleep {long}")), "", "{number}");
    }
}

#[test]
fn the_host_ends_with_its_source_and_gives_its_status() {
    let scratch = Scratch::new("status");
    let file = scratch.file(
        "rules.cotl",
        r#"on job mode queue 3 {
  proc.run ["sleep", "0.2"]
  out.print f"done {event.line}"
}

on job when event.line == "waits" {
  defer { out.print "let go" }
  wait 1h
}
"#,
    );
    // The runs that go on, and those that wait their turn, are done; a run that
    // waits for a time is ended as stopped, with its deferred steps.
    let ended = with_source(&file, "job", "printf '%s\\n' a waits b");
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(out(&ended), "let go\ndone a\ndone waits\ndone b\n");

    // A source that ends with another status, or by a signal: 1.
    let ended = with_source(&file, "job", "echo a; exit 3");
    assert_eq!(ended.status.code(), Some(1));
    assert_eq!(out(&ended), "done a\n");
    let ended = with_source(&file, "job", "kill -KILL $$");
    assert_eq!(ended.status.code(), Some(1));
}

#[test]
fn nothing_of_the_source_is_left_when_the_host_has_ended() {
    let scratch = Scratch::new("source");
    let (left, stubborn) = (own_time(38), own_time(39));
    let file = scratch.file("rules.cotl", "on job {\n  out.print event.line\n}\n");
    // A source that ends and leaves a program of its group behind: that program is
    // ended with the host, and the status is that of the source.
    let source = format!("sleep {left} > /dev/null & echo a");
    let ended = with_source(&file, "job", &source);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(out(&ended), "a\n");
    assert_eq!(running_as(&format!("sleep {left}")), "");

    // A source that takes no TERM: at a signal the host sends it TERM at once, and
    // KILL after 5 s to what still runs.
    let source = format!("trap '' TERM; echo b; sleep {stubborn}");
    let words = [
        file.as_str(),
        "--lines",
        "job",
        "--",
        "sh",
        "-c",
        source.as_str(),
    ];
    let (ended, took) = signalled(&words, &[400]);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(out(&ended), "b\n");
    assert!(
        took > Duration::from_secs(5) && took < Duration::from_secs(8),
        "{took:?}"
    );
    assert_eq!(running_as(&format!("sleep {stubborn}")), "");
}

/// A `for` over a stream that cannot be opened fails, and does not go through nothing.
#[test]
fn a_stream_that_cannot_be_opened_fails_its_for() {
    let scratch = Scratch::new("no-stream");
    let file = scratch.file(
        "rules.cotl",
        r#"on job {
  for line in file.lines(path.join([script.dir, "nowhere"])) { out.print line }
  out.print "never"
}
"#,
    );
    let place = scratch.file(
        "place.json",
        r#"{"place": "streams", "level": 3, "packs": ["clock", "env", "file", "files", "proc", "out", "script"],
            "only": ["clock.*", "env", "file.*", "proc.*", "out.*", "script.dir"], "parallel": 8}"#,
    );
    let ended = served(&[
        "--place", &place, &file, "--lines", "job", "--", "echo", "go",
    ]);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(out(&ended), "");
    let told = err(&ended);
    assert!(told.contains("rules.cotl:2: failed: not_there: "), "{told}");
    assert_eq!(told.lines().count(), 1, "{told}");
}

/// The place `serve` is of level 2 and has streams. A rule that follows one without an end, and
/// waits at each element, comes to its limit: no wait begins its units anew there.
#[test]
fn a_rule_goes_through_a_file_and_through_what_a_program_writes() {
    let scratch = Scratch::new("streams");
    scratch.file("names", "ada\ngrace\nhedy\n");
    let file = scratch.file(
        "rules.cotl",
        r#"on job when event.line == "read" {
  defer { file.write path.join([script.dir, "done"]) text="" }
  for name in file.lines(path.join([script.dir, "names"])) where name != "grace" {
    wait 1ms
    out.print name
  }
  proc.start ["printf", "1\\n2\\n3\\n"] output="read" as numbers
  for n in proc.lines(numbers) take 2 { out.print n }
}

on job when event.line == "follow" {
  defer { file.write path.join([script.dir, "over"]) text="" }
  proc.start ["yes"] output="read" as all
  for _line in proc.lines(all) { wait 1ms }
}
"#,
    );
    // A run that waits ends with its source, so the source stays until the run is over.
    let until = |mark: &str| {
        let mark = scratch.0.join(mark);
        format!("until [ -e '{}' ]; do sleep 0.02; done", mark.display())
    };
    let source = format!("echo read; {}", until("done"));
    let ended = with_source(&file, "job", &source);
    assert_eq!((&*out(&ended), &*err(&ended)), ("ada\nhedy\n1\n2\n", ""));
    assert_eq!(ended.status.code(), Some(0));

    let place = scratch.file(
        "place.json",
        r#"{"place": "small", "level": 2, "packs": ["clock", "file", "files", "out", "proc", "script"],
            "only": ["file.*", "out.*", "proc.start", "proc.lines", "script.dir"],
            "units": 300, "calls": 100}"#,
    );
    let source = format!("echo follow; {}", until("over"));
    let ended = served(&[
        "--place", &place, &file, "--lines", "job", "--", "sh", "-c", &source,
    ]);
    let told = err(&ended);
    assert!(told.contains("rules.cotl:14: failed: limit: "), "{told}");
    assert_eq!(told.lines().count(), 1, "{told}");
}

#[test]
fn a_started_program_ends_with_its_run_and_not_with_the_host() {
    let scratch = Scratch::new("started");
    let (ends, stays) = (own_time(34), own_time(35));
    let file = scratch.file(
        "rules.cotl",
        &r#"on job when event.line == "start" {
  proc.start ["sleep", "ENDS"]
  proc.start ["sleep", "STAYS"] stay=true
  out.print "started"
}

on job when event.line == "look" {
  proc.run ["pgrep", "-f", "sleep ENDS"] ok=[0, 1] output="drop" as gone
  proc.run ["pgrep", "-f", "sleep STAYS"] ok=[0, 1] output="drop" as stays
  out.print f"ends: {gone.exit_status}, stays: {stays.exit_status}"
  proc.run ["pkill", "-f", "sleep STAYS"]
}
"#
        .replace("ENDS", &ends)
        .replace("STAYS", &stays),
    );
    let ended = with_source(&file, "job", "echo start; sleep 0.6; echo look; sleep 0.3");
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    // The program without `stay` was ended when its run ended, while the host went
    // on; the one with `stay` ran on.
    assert_eq!(out(&ended), "started\nends: 1, stays: 0\n");
    assert_eq!(running_as(&format!("sleep ({ends}|{stays})")), "");
}

#[test]
fn nothing_is_started_where_the_files_or_the_command_line_are_wrong() {
    let scratch = Scratch::new("wrong");
    let good = scratch.file("good.cotl", "on job {\n  out.print \"x\"\n}\n");
    let marker = scratch.0.join("started");
    let touch = format!("touch {}", marker.display());

    // An error of a file: each finding as `cotl check` writes it, and status 2.
    let bad = scratch.file("bad.cotl", "on job {\n  out.print nothing_here\n}\n");
    let ended = served(&[&good, &bad, "--lines", "job", "--", "sh", "-c", &touch]);
    assert_eq!(ended.status.code(), Some(2));
    assert!(err(&ended).contains("bad.cotl:2:"), "{}", err(&ended));
    // An example that does not hold is an error of its file.
    let untrue = scratch.file(
        "untrue.cotl",
        "on job {\n  out.print \"x\"\n}\nexample {event: {}} gives [\"proc.run\"]\n",
    );
    let ended = served(&[&untrue, "--lines", "job", "--", "sh", "-c", &touch]);
    assert_eq!(ended.status.code(), Some(2));
    assert!(err(&ended).contains("bad_example"), "{}", err(&ended));
    // An event that no source gives.
    let ended = served(&[&good, "--lines", "other", "--", "sh", "-c", &touch]);
    assert_eq!(ended.status.code(), Some(2));
    assert!(err(&ended).contains("no_event"), "{}", err(&ended));
    assert!(!marker.exists());

    // The command line.
    for (words, said) in [
        (
            vec![good.as_str(), "--", "sh", "-c", touch.as_str()],
            "--lines NAME says what its lines are",
        ),
        (
            vec![good.as_str(), "--lines", "job"],
            "which stands after `--`",
        ),
        (
            vec![
                good.as_str(),
                "--lines",
                "Job",
                "--",
                "sh",
                "-c",
                touch.as_str(),
            ],
            "is no name of an event",
        ),
        (
            vec![
                good.as_str(),
                "--lines",
                "clock.tick",
                "--",
                "sh",
                "-c",
                touch.as_str(),
            ],
            "both have `clock.tick`",
        ),
        (
            vec![good.as_str(), "--lines", "job", "--"],
            "a program stands after `--`",
        ),
        (
            vec!["--lines", "job", "--", "sh", "-c", touch.as_str()],
            "cotl serve: no file is named\nusage: cotl serve ",
        ),
        (
            vec![good.as_str(), "--nothing"],
            "cotl serve: no option is named --nothing\nusage: cotl serve ",
        ),
        (
            vec![
                good.as_str(),
                "--lines",
                "job",
                "--lines=job",
                "--",
                "sh",
                "-c",
                touch.as_str(),
            ],
            "cotl serve: --lines is given twice\n",
        ),
        (
            vec![good.as_str(), "-trace"],
            "cotl serve: no option is named -trace: a file of that name is written ./-trace\n",
        ),
    ] {
        let ended = served(&words);
        assert_eq!(ended.status.code(), Some(2), "{words:?}");
        assert!(err(&ended).contains(said), "{words:?}: {}", err(&ended));
        assert!(!marker.exists(), "{words:?}");
    }
    // A source that cannot be started.
    let ended = served(&[&good, "--lines", "job", "--", "no-such-program-of-cotl"]);
    assert_eq!(ended.status.code(), Some(2));
    assert!(
        err(&ended).contains("cotl serve: the source: "),
        "{}",
        err(&ended)
    );
    // Rules that nothing sets off.
    let quiet = scratch.file("quiet.cotl", "action a() {\n  out.print \"x\"\n}\n");
    let ended = served(&[&quiet]);
    assert_eq!(ended.status.code(), Some(2));
    assert!(err(&ended).contains("nothing sets a rule of these files off"));
}

#[test]
fn the_place_is_of_level_2_and_a_file_gives_one_of_level_3() {
    let scratch = Scratch::new("place");
    // A `while` is of level 3: the place `serve` does not take it.
    let file = scratch.file(
        "loop.cotl",
        "on job {\n  let n = 0\n  while n < 3 {\n    set n += 1\n  }\n  out.print text(n)\n}\n",
    );
    let ended = with_source(&file, "job", "echo go");
    assert_eq!(ended.status.code(), Some(2));
    assert!(err(&ended).contains("not_here"), "{}", err(&ended));

    let place = scratch.file(
        "place.json",
        r#"{"place": "streams", "level": 3, "packs": ["clock", "env", "file", "files", "proc", "out", "script"],
            "only": ["clock.*", "env", "file.*", "proc.*", "out.*"], "parallel": 8}"#,
    );
    let ended = served(&[
        "--place", &place, &file, "--lines", "job", "--", "echo", "go",
    ]);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(out(&ended), "3\n");

    // A place of a file has no more than the place `serve` may have.
    let more = scratch.file(
        "more.json",
        r#"{"place": "more", "level": 3, "packs": ["clock", "env", "file", "files", "proc", "out", "script"],
            "only": ["clock.*", "env", "file.*", "proc.*", "out.*", "script.*"], "parallel": 8}"#,
    );
    let ended = served(&[
        "--place", &more, &file, "--lines", "job", "--", "echo", "go",
    ]);
    assert_eq!(ended.status.code(), Some(2));
    assert!(
        err(&ended).contains(
            "the place has more than the place `serve` may have: it mounts `script.bytes`"
        ),
        "{}",
        err(&ended)
    );
}

#[test]
fn the_tool_reads_and_describes_at_the_place_of_the_host() {
    let scratch = Scratch::new("tool");
    let file = scratch.file(
        "rules.cotl",
        "on journal, clock.tick 1h {\n  out.print \"x\"\n}\n",
    );
    let checked = cotl()
        .args(["check", "--place", "serve", "--lines", "journal", &file])
        .ended();
    assert_eq!(checked.status.code(), Some(0), "{}", out(&checked));
    // Without the source, the place has no such event.
    let checked = cotl().args(["check", "--place", "serve", &file]).ended();
    assert_eq!(checked.status.code(), Some(1));
    assert!(out(&checked).contains("no_event"), "{}", out(&checked));

    // With the name of the lines and the file of a place, the tool reads as the host
    // does with the same two: at that place, held to what the host may have.
    let place = scratch.file(
        "place.json",
        r#"{"place": "streams", "level": 3, "packs": ["clock", "env", "file", "files", "proc", "out", "script"],
            "only": ["clock.*", "env", "file.*", "proc.*", "out.*"], "parallel": 8}"#,
    );
    let loops = scratch.file(
        "loop.cotl",
        "on journal {\n  let n = 0\n  while n < 3 {\n    set n += 1\n  }\n  out.print text(n)\n}\n",
    );
    for command in ["check", "effects"] {
        let read = cotl()
            .args([command, "--place", &place, "--lines", "journal", &loops])
            .ended();
        assert_eq!(read.status.code(), Some(0), "{command}: {}", err(&read));
    }
    let at = format!("{loops}:1");
    let tried = cotl()
        .args(["try", "--place", &place, "--lines", "journal", &at])
        .ended();
    assert_eq!(tried.status.code(), Some(0), "{}", err(&tried));
    assert_eq!(
        out(&tried),
        format!(
            "on journal: set off\n{loops}:6: out.print \"3\"\ngives none\nused 21 units, 1 call\n"
        )
    );
    // At the place `serve` the same file has an error, and the place of scripts
    // takes no source.
    let read = cotl()
        .args(["check", "--place", "serve", "--lines", "journal", &loops])
        .ended();
    assert_eq!(read.status.code(), Some(1));
    let read = cotl()
        .args(["check", "--place", "run", "--lines", "journal", &loops])
        .ended();
    assert_eq!(read.status.code(), Some(2));
    assert!(
        err(&read).contains("the place `run` takes none"),
        "{}",
        err(&read)
    );

    let described = cotl()
        .args(["describe", "--json", "place", "serve"])
        .ended();
    assert_eq!(described.status.code(), Some(0));
    let told = out(&described);
    let place = told.lines().next().unwrap_or_default();
    assert!(
        place.starts_with(
            r#"{"kind": "place", "place": "serve", "level": 2, "packs": ["clock", "env", "file", "files", "proc", "out", "script", "http"], "versions""#
        ),
        "{place}"
    );
    assert!(
        place.contains(r#""keeps": false, "units": 10000000, "calls": 10000, "parallel": 64"#),
        "{place}"
    );
    // The events of the clock are mounted, and what is of a script alone is not.
    assert!(told.contains(r#""name": "clock.tick""#));
    assert!(told.contains(r#""name": "clock.at""#));
    for name in [
        "script.fail",
        "script.input",
        "script.lines",
        "script.terminal",
    ] {
        assert!(!told.contains(&format!("\"name\": \"{name}\"")), "{name}");
    }
}

#[test]
fn with_json_what_the_host_says_is_lines_of_json() {
    let scratch = Scratch::new("json");
    let file = scratch.file(
        "rules.cotl",
        r#"on job when event.line == "fails" {
  out.print "begins"
  proc.run ["false"]
}

on job when event.n > 1 {
  out.print "never"
}
"#,
    );
    // A rule that is set off, with `--trace`; a condition that fails; and a run that
    // fails: each is one object on one line.
    let ended = served(&[
        "--json", "--trace", &file, "--lines", "job", "--", "echo", "fails",
    ]);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(out(&ended), "begins\n");
    let said = err(&ended);
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(lines.len(), 5, "{said}");
    assert_eq!(
        lines[..4],
        [
            format!(r#"{{"kind": "rule", "file": "{file}", "line": 1, "rule": "on job"}}"#),
            format!(
                r#"{{"kind": "call", "file": "{file}", "line": 2, "call": "out.print \"begins\""}}"#
            ),
            format!(
                r#"{{"kind": "call", "file": "{file}", "line": 3, "call": "proc.run [\"false\"]"}}"#
            ),
            format!(
                r#"{{"kind": "run", "file": "{file}", "line": 6, "ended": "failed", "code": "not_there", "message": "the record has no field `n`", "by": "language", "about": {{"name": "n"}}}}"#
            ),
        ],
        "{said}"
    );
    let failed =
        format!(r#"{{"kind": "run", "file": "{file}", "line": 3, "ended": "failed", "code": ""#);
    assert!(
        lines[4].starts_with(&failed) && lines[4].ends_with("\"}"),
        "{said}"
    );
    // The same without `--json`, for a person.
    let ended = served(&[&file, "--lines", "job", "--", "echo", "fails"]);
    let said = err(&ended);
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(lines.len(), 2, "{said}");
    assert_eq!(
        lines[0],
        format!("{file}:6: failed: not_there: the record has no field `n`")
    );
    assert!(
        lines[1].starts_with(&format!("{file}:3: failed: ")),
        "{said}"
    );

    // An error of a file is a finding, as `cotl check --json` writes it, and what the
    // host says of itself is of the kind `host`.
    let bad = scratch.file("bad.cotl", "on job {\n  nothing.here\n}\n");
    let ended = served(&["--json", &bad, "--lines", "job", "--", "true"]);
    assert_eq!(ended.status.code(), Some(2));
    let said = err(&ended);
    assert_eq!(said.lines().count(), 1, "{said}");
    assert!(
        said.starts_with(&format!(
            r#"{{"kind": "finding", "file": "{bad}", "line": 2, "column": 3, "#
        )),
        "{said}"
    );
    let checked = cotl()
        .args([
            "check", "--json", &bad, "--place", "serve", "--lines", "job",
        ])
        .ended();
    // The check ends with its summary, which the host has none of.
    let summary = r#"{"kind": "summary", "files": 1, "errors": 1, "warnings": 0}"#;
    assert_eq!(out(&checked), format!("{said}{summary}\n"));
    let none = scratch.file("none.cotl", "fn one() = 1\n");
    let ended = served(&["--json", &none]);
    assert_eq!(ended.status.code(), Some(2));
    assert_eq!(
        err(&ended),
        "{\"kind\": \"host\", \"message\": \"nothing sets a rule of these files off: no rule names an event of the clock or `file.changed`, and no source is given\"}\n"
    );
}

/// Errors that a step kept and that nobody took: a person reads them before the line of
/// the failure, and with `--json` that line has them, so that each line stays one of
/// JSON.
#[test]
fn kept_errors_that_nobody_took_are_told_with_the_run() {
    let scratch = Scratch::new("kept-errors");
    let file = scratch.file(
        "rules.cotl",
        r#"on line when event.line == "short" {
  proc.run ["sh", "-c", "echo one >&2; echo two >&2; exit 3"] errors="keep"
}
on line when event.line == "none" {
  proc.run ["sh", "-c", "exit 3"] errors="keep"
}
on line when event.line == "long" {
  proc.run ["sh", "-c", "printf 'begin'; head -c 70000 /dev/zero | tr '\\0' e >&2; echo end >&2; exit 3"] errors="keep" output="keep"
}
"#,
    );
    let says = |line: u32| format!("{file}:{line}: failed: exit: sh ended with status 3\n");
    let ended = with_source(&file, "line", "echo short");
    assert_eq!(err(&ended), format!("one\ntwo\n{}", says(2)));
    let ended = with_source(&file, "line", "echo none");
    assert_eq!(err(&ended), says(5));

    let json = |event: &str| {
        let source = format!("echo {event}");
        let words = [
            &*file, "--json", "--lines", "line", "--", "sh", "-c", &source,
        ];
        err(&served(&words))
    };
    let line = |line: u32, more: &str| {
        format!(
            "{{\"kind\": \"run\", \"file\": \"{file}\", \"line\": {line}, \"ended\": \"failed\", \"code\": \"exit\", \"message\": \"sh ended with status 3\", \"by\": \"host\"{more}}}\n"
        )
    };
    assert_eq!(json("short"), line(2, r#", "errors": "one\ntwo""#));
    assert_eq!(json("none"), line(5, ""));
    // Of a long text, the end.
    let end = format!("{}end", "e".repeat((64 << 10) - 3));
    assert_eq!(json("long"), line(8, &format!(r#", "errors": "{end}""#)));
}

/// A rule talks with a program that its run started, hands a `for` over its lines a
/// time, and starts a script with the tool.
#[test]
fn a_rule_talks_with_a_program_and_starts_a_script() {
    let scratch = Scratch::new("talks");
    scratch.file(
        "work.cotl",
        "action main(name) { out.print f\"worked on {name}\" }\n",
    );
    let file = scratch.file(
        "rules.cotl",
        r#"on line mode parallel {
  proc.start ["sh", "-c", "sleep 0.3; tr a-z A-Z"] input_open=true to=f"{script.dir}/{event.line}" as p
  # More than the pipe holds: other runs go on meanwhile.
  proc.write p text=join([event.line for _ in range(50000)], "")
  proc.wait p
  out.print len(file.read(f"{script.dir}/{event.line}"))
  proc.run [script.tool, "run", f"{script.dir}/work.cotl", event.line]
}
"#,
    );
    let place = scratch.file(
        "place.json",
        &include_str!("../../run/serve.json").replace("\"level\": 2", "\"level\": 3"),
    );
    let words = [
        &*file,
        "--place",
        &place,
        "--lines",
        "line",
        "--",
        "printf",
        "aa\\nbb\\n",
    ];
    let ended = served(&words);
    let mut lines: Vec<String> = out(&ended).lines().map(str::to_owned).collect();
    lines.sort();
    let wanted = ["100000", "100000", "worked on aa", "worked on bb"];
    assert_eq!(
        (lines, err(&ended)),
        (wanted.map(str::to_owned).to_vec(), String::new())
    );
}

#[test]
fn an_example_of_a_used_file_that_does_not_hold_starts_no_source() {
    let scratch = Scratch::new("used-example");
    let touched = scratch.0.join("started");
    scratch.file("lib.cotl", "fn two() = 2\nexample two() gives 3\n");
    let rules = scratch.file(
        "rules.cotl",
        "use \"lib.cotl\" as lib\non job {\n  out.print lib.two()\n}\n",
    );
    let touch = format!("touch '{}'; echo x", touched.display());
    let ended = with_source(&rules, "job", &touch);
    assert_eq!(ended.status.code(), Some(2));
    assert!(
        err(&ended).contains(
            ":1:5: error bad_example: the file `lib.cotl` has an example that does not hold, at 2:1: the example gives 2, and not 3\n"
        ),
        "{}",
        err(&ended)
    );
    assert_eq!(out(&ended), "");
    assert!(!touched.exists(), "the source was started");
}

/// A scene of events is played to the rules from a file: the source is `cat`, and what
/// the actions and the facts would give is assumed.
#[test]
fn a_scene_is_played_with_what_is_assumed() {
    let scratch = Scratch::new("scene");
    let file = scratch.file(
        "rules.cotl",
        "on job when env(\"WHO\") == \"me\" {\n  proc.read [\"date\"] as day\n  out.print f\"{event_name} {event.n} on {day}\"\n}\n",
    );
    let scene = scratch.file("scene.jsonl", "{\"n\": 1}\n{\"n\": 2}\n");
    let played = |options: &[&str]| {
        cotl()
            .args(["serve", "--lines", "job"])
            .args(options)
            .args([&file, "--", "cat", &scene])
            .ended()
    };
    let ended = played(&[
        "--dry-run",
        "--assume",
        "proc.read=\"a Monday\"",
        "--assume",
        "env=\"me\"",
    ]);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    let turn = |n: u32| {
        format!("{file}:2: proc.read [\"date\"]\n{file}:3: out.print \"job {n} on a Monday\"\n")
    };
    assert_eq!(out(&ended), turn(1) + &turn(2));

    for (options, says) in [
        (
            &["--dry-run", "--assume", "nope=1"][..],
            "cotl serve: --assume nope: the place `serve` has no action and no fact of that name",
        ),
        (
            &["--dry-run", "--assume", "env=1", "--assume=env=2"][..],
            "cotl serve: --assume env is given twice",
        ),
        (
            &["--assume", "env=1"][..],
            "cotl serve: --assume says what a host with --dry-run assumes",
        ),
    ] {
        let ended = played(options);
        assert_eq!(ended.status.code(), Some(2), "{options:?}");
        assert_eq!(out(&ended), "", "{options:?}");
        assert!(err(&ended).starts_with(says), "{}", err(&ended));
    }
}

/// A host that is worked out assumes a value for a call with its arguments, and ends with
/// the status 2 at a use that fits none of them, in a condition as in a step: it does
/// nothing of what the rule or another one asks from then on.
#[test]
fn a_host_assumes_by_the_arguments_of_a_use_and_ends_at_one_that_fits_none() {
    let scratch = Scratch::new("serve-calls");
    let scene = scratch.file("scene.jsonl", "{\"n\": \"1\"}\n{\"n\": \"2\"}\n");
    let played = |rules: &str, assumed: &[&str]| {
        let file = scratch.file("rules.cotl", rules);
        let mut served = cotl();
        served.args(["serve", "--lines", "job", "--dry-run"]);
        for one in assumed {
            served.args(["--assume", one]);
        }
        let ended = served.args([&file, "--", "cat", &scene]).ended();
        (ended.status.code(), out(&ended), err(&ended), file)
    };
    let steps = "on job mode queue {\n  let who = env(event.n) ?? \"nobody\"\n  out.print who\n}\n";
    let (status, said, wrong, file) = played(steps, &["env(\"1\")=\"a\"", "env(\"2\")=\"b\""]);
    assert_eq!(status, Some(0), "{wrong}");
    assert_eq!(
        said,
        format!("{file}:3: out.print \"a\"\n{file}:3: out.print \"b\"\n")
    );
    let (status, said, wrong, _) = played(steps, &["env(\"1\")=\"a\""]);
    assert_eq!(status, Some(2), "{said}{wrong}");
    assert!(!said.contains("nobody"), "{said}");
    assert!(
        wrong.contains(&format!(
            "{file}:2: not_assumed: nothing is given for `env(\"2\")`"
        )),
        "{wrong}"
    );
    // In a condition, and for an action.
    let condition = "on job when env(event.n) != \"b\" { out.print \"set off\" }\n";
    let (status, said, wrong, _) = played(condition, &["env(\"2\")=\"b\""]);
    assert_eq!((status, said.as_str()), (Some(2), ""), "{wrong}");
    assert!(
        wrong.contains(&format!(
            "{file}:1: not_assumed: nothing is given for `env(\"1\")`"
        )),
        "{wrong}"
    );
    let action = "on job mode queue {\n  proc.read [\"say\", event.n] retry 2 as said else { out.print \"else\" }\n  out.print said\n}\n";
    let (status, said, wrong, _) = played(action, &["proc.read([\"say\", \"1\"])=\"one\""]);
    assert_eq!(status, Some(2), "{said}{wrong}");
    assert!(!said.contains("else"), "{said}");
    assert!(
        wrong.contains(&format!(
            "{file}:2: not_assumed: nothing is given for `proc.read"
        )),
        "{wrong}"
    );
    // Nothing of the machine is read from there on, also by a step that is deferred.
    let file = scratch.file(
        "rules.cotl",
        "on job {\n  defer { out.print file.read(\"/dev/fd/3\") }\n  out.print env(event.n)\n}\n",
    );
    let ended = std::process::Command::new("sh")
        .args([
            "-c",
            "printf left | { \"$@\" 3<&0 </dev/null; cat; }",
            "sh",
            env!("CARGO_BIN_EXE_cotl"),
        ])
        .args([
            "serve",
            "--lines",
            "job",
            "--dry-run",
            "--assume",
            "env(\"2\")=\"b\"",
        ])
        .args([&file, "--", "cat", &scene])
        .ended();
    assert_eq!(out(&ended), "left", "{}", err(&ended));
}

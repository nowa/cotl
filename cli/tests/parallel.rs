//! The uses of a call with `parallel` as `cotl run` does them: by threads of the
//! host, each a host of its own for the use that it does. What is looked at is what a
//! shell would see, and what is left on the disk and among the processes.

use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

mod common;

use common::{Starts, own_time, running};

/// A folder of one test, which is removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let folder =
            common::temp_dir().join(format!("cotl-parallel-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("the folder is made");
        Self(folder)
    }

    fn file(&self, name: &str, text: &str) -> String {
        let path = self.0.join(name);
        std::fs::write(&path, text).expect("the file is written");
        path.to_str().expect("a path of UTF-8").to_owned()
    }

    fn path(&self) -> &str {
        self.0.to_str().expect("a path of UTF-8")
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

/// Runs a script with the options that stand before it.
fn run(options: &[&str], script: &str, words: &[&str]) -> Output {
    cotl()
        .arg("run")
        .args(options)
        .arg(script)
        .args(words)
        .ended()
}

fn out(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn err(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// The ways in which the uses of a call with `parallel` are done.
const WAYS: [&str; 3] = ["threads", "processes", "turns"];

/// Starts the tool on a script and sends it INT at each of the times, counted from
/// its start. What is given back is how it ended, and how long that took.
fn interrupted(options: &[&str], script: &str, at: &[u64]) -> (Output, Duration) {
    let began = Instant::now();
    let tool = cotl()
        .arg("run")
        .args(options)
        .arg(script)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .started();
    for millis in at {
        let left = Duration::from_millis(*millis).saturating_sub(began.elapsed());
        std::thread::sleep(left);
        let sent = Command::new("kill")
            .args(["-INT", &tool.id().to_string()])
            .status()
            .unwrap();
        assert!(sent.success());
    }
    let ended = tool.ended();
    (ended, began.elapsed())
}

#[test]
fn the_uses_give_the_same_by_threads_and_in_turns() {
    let scratch = Scratch::new("same");
    scratch.file("lib.cotl", "action double(n: int) {\n  return n * 2\n}\n");
    let script = scratch.file(
        "script.cotl",
        r#"use "lib.cotl" as lib

let scale = 10

action main() {
  _square n each n in range(6) parallel 4 as squares
  out.print json.text(squares)
  lib.double n each n in [1, 2, 3] parallel 3 as doubles
  out.print json.text(doubles)
  _inner k each k in range(3) parallel 3 as inner
  out.print json.text(inner)
  _square n each n in [] parallel 2 as nothing
  out.print json.text(nothing)
}

action _square(n: int) {
  return {n: n, square: n * n * scale, parts: [f"{n}", [n, none, true, 1.5, 2s]]}
}

# A call for each element inside a use, of which each starts a program.
action _inner(k: int) {
  proc.read ["echo", f"{k}.{j}"] each j in range(4) concurrent 4 as said
  _square j each j in [k] parallel 2 as nested
  return [join(said, " "), nested[0].square]
}
"#,
    );
    let gave: Vec<String> = WAYS
        .iter()
        .map(|way| {
            let ended = run(&["--parallel", way], &script, &[]);
            assert_eq!(ended.status.code(), Some(0), "{way}: {}", err(&ended));
            assert_eq!(err(&ended), "", "{way}");
            out(&ended)
        })
        .collect();
    assert_eq!(gave[0], gave[1]);
    let lines: Vec<&str> = gave[0].lines().collect();
    assert_eq!(lines.len(), 4);
    assert!(
        lines[0]
            .starts_with(r#"[{"n": 0, "square": 0, "parts": ["0", [0, null, true, 1.5, 2]]}, "#),
        "{}",
        lines[0]
    );
    assert_eq!(lines[1], "[2, 4, 6]");
    assert_eq!(
        lines[2],
        r#"[["0.0 0.1 0.2 0.3", 0], ["1.0 1.1 1.2 1.3", 10], ["2.0 2.1 2.2 2.3", 40]]"#
    );
    assert_eq!(lines[3], "[]");
}

#[test]
fn a_value_that_holds_a_list_twice_goes_to_a_use_and_back() {
    let scratch = Scratch::new("shared");
    let under = scratch.path();
    // Sixty lists, each of the one before it twice. Written out as a tree it would
    // be more than a machine holds: it goes over as the sixty lists that it is, to a
    // use, back from one, in a failure, and to an action of a pack.
    let script = scratch.file(
        "script.cotl",
        &format!(
            r#"action main() {{
  let x = "a"
  for i in range(60) {{ set x = [x, x] }}
  _more x each k in [1, 2] parallel 2 as got
  out.print f"{{len(got)}} {{len(got[0])}} {{len(got[1][1][0].held)}}"
  _fails x each k in [1] parallel 1 else {{ out.print f"{{failed.code}} {{len(failed.result)}}" }}
  file.write f"{under}/n-{{len(v)}}" text=text(len(v)) each v in [x, x] parallel 2
}}

action _more(v: list) {{
  let y = {{held: v}}
  for i in range(60) {{ set y = {{held: [y, y, v]}} }}
  return [v, [y, y]]
}}

action _fails(v: list) {{
  fail {{code: "mine", message: "no", result: [v, v, v]}}
}}
"#
        ),
    );
    for way in WAYS {
        let began = Instant::now();
        let ended = run(&["--parallel", way], &script, &[]);
        assert_eq!(ended.status.code(), Some(0), "{way}: {}", err(&ended));
        assert_eq!(out(&ended), "2 2 3\nmine 3\n", "{way}");
        assert!(
            began.elapsed() < Duration::from_secs(5),
            "{way}: {:?}",
            began.elapsed()
        );
    }
}

#[test]
#[cfg(target_os = "linux")]
fn the_uses_are_done_by_threads_that_stay() {
    let scratch = Scratch::new("threads");
    let script = scratch.file(
        "script.cotl",
        r#"action main() {
  _same n each n in range(40) parallel 3 as gave
  out.print text(len(file.list("/proc/self/task")))
}

action _same(n: int) {
  return n
}
"#,
    );
    let threads = run(&[], &script, &[]);
    assert_eq!(threads.status.code(), Some(0), "{}", err(&threads));
    // The loop of the host, and a thread for each use that goes on at a time: as
    // many as the call says, whatever the machine has of cores.
    assert_eq!(out(&threads).trim(), "4");
    let turns = run(&["--parallel", "turns"], &script, &[]);
    assert_eq!(out(&turns).trim(), "1");
}

#[test]
fn several_cores_are_used() {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    if cores < 4 {
        common::not_run(&format!("this machine gives it {cores} cores of the 4"));
        return;
    }
    let scratch = Scratch::new("cores");
    let script = scratch.file(
        "script.cotl",
        r#"action main() {
  _count n each n in range(4) parallel 4 as sums
  out.print json.text(sums)
}

action _count(n: int) {
  let i = 0
  let sum = 0
  while i < 300000 {
    set sum += i % 7
    set i += 1
  }
  return sum + n
}
"#,
    );
    let time = |way: &str| {
        let began = Instant::now();
        let ended = run(&["--parallel", way], &script, &[]);
        assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
        (out(&ended), began.elapsed())
    };
    // Other programs may have the cores for a while, which makes the threads slower and
    // never faster than one core: one time that shows it is enough.
    let mut took = Vec::new();
    for _ in 0..12 {
        let ((by_threads, threads), (in_turns, turns)) = (time("threads"), time("turns"));
        assert_eq!(by_threads, in_turns);
        if threads * 10 < turns * 8 {
            return;
        }
        took.push((threads, turns));
    }
    panic!("by threads and in turns: {took:?}");
}

#[test]
fn what_a_use_made_for_a_while_is_there_until_the_run_ends() {
    let scratch = Scratch::new("temps");
    let under = scratch.path();
    let script = scratch.file(
        "script.cotl",
        &format!(
            r#"action main() {{
  _make n each n in range(4) parallel 4 as made
  for path in made {{
    out.print f"{{file.exists(path)}} {{file.read(path)}}"
  }}
  out.print join(made, " ")
}}

action _make(n: int) {{
  file.temp under="{under}" prefix="made-" as path
  file.write path text=f"piece {{n}}"
  file.temp under="{under}" prefix="kept-" keep=true as kept
  return path
}}
"#
        ),
    );
    for way in WAYS {
        let ended = run(&["--parallel", way], &script, &[]);
        assert_eq!(ended.status.code(), Some(0), "{way}: {}", err(&ended));
        let said = out(&ended);
        let lines: Vec<&str> = said.lines().collect();
        // The run has what its uses made, after they have ended.
        assert_eq!(
            lines[..4],
            [
                "true piece 0",
                "true piece 1",
                "true piece 2",
                "true piece 3"
            ],
            "{way}"
        );
        // And nothing of it is left when the run has ended, but what was to stay.
        for path in lines[4].split(' ') {
            assert!(path.starts_with(&format!("{under}/made-")), "{path}");
            assert!(!std::path::Path::new(path).exists(), "{way}: {path}");
        }
    }
    let kept = std::fs::read_dir(&scratch.0)
        .unwrap()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("kept-"))
        .count();
    assert_eq!(kept, 4 * WAYS.len());
}

#[test]
fn the_earliest_use_that_failed_gives_the_status_and_stop_ends_the_run() {
    let scratch = Scratch::new("fails");
    let script = scratch.file(
        "script.cotl",
        r#"action main(stops: bool = false) {
  defer { out.print "tidied main" }
  _work n stops=stops each n in [0, 3, 5, 0] parallel 4
  out.print "never"
}

action _work(n: int, stops: bool) {
  defer { out.error f"tidied {n}" }
  if stops and n == 3 { stop }
  if n > 0 { script.fail f"no {n}" status=n }
}
"#,
    );
    for way in WAYS {
        let ended = run(&["--parallel", way], &script, &[]);
        assert_eq!(ended.status.code(), Some(3), "{way}");
        assert_eq!(out(&ended), "tidied main\n", "{way}");
        let told = err(&ended);
        // Every use that had begun did what it put off, and the failure is told
        // once. By threads all four had begun when the second failed; in turns a use
        // that waits for nothing is over before the next begins, and none begins
        // after one that failed.
        let began = if way == "turns" { 2 } else { 4 };
        assert_eq!(told.matches("tidied").count(), began, "{way}: {told}");
        assert!(told.ends_with(":10: failed: no 3\n"), "{way}: {told}");

        let stopped = run(&["--parallel", way], &script, &["--stops"]);
        assert_eq!(stopped.status.code(), Some(0), "{way}: {}", err(&stopped));
        assert_eq!(out(&stopped), "tidied main\n", "{way}");
    }
}

#[test]
fn a_signal_ends_the_uses_and_each_does_what_it_put_off() {
    let scratch = Scratch::new("signal");
    let long = own_time(31);
    let script = scratch.file(
        "script.cotl",
        &r#"action main() {
  defer { out.print "left main" }
  _work n each n in [1, 2, 3] parallel 3
  out.print "never"
}

action _work(n: int) {
  defer { out.print f"left {n}" }
  if n == 2 { while true { } }
  if n == 3 { wait 100s }
  proc.run ["sleep", "LONG"]
}
"#
        .replace("LONG", &long),
    );
    for way in WAYS {
        let (ended, took) = interrupted(&["--parallel", way], &script, &[500]);
        assert_eq!(ended.status.code(), Some(130), "{way}: {}", err(&ended));
        let said = out(&ended);
        let mut left: Vec<&str> = said.lines().collect();
        // The uses first, in whatever order, and then the action that waited for them.
        assert_eq!(left.pop(), Some("left main"), "{way}: {said}");
        left.sort_unstable();
        // In turns the use that computes never lets the third one begin.
        let began: &[&str] = match way {
            "turns" => &["left 1", "left 2"],
            _ => &["left 1", "left 2", "left 3"],
        };
        assert_eq!(left, began, "{way}");
        assert_eq!(err(&ended), "", "{way}");
        assert!(took < Duration::from_secs(4), "{way}: {took:?}");
        assert_eq!(running(&format!("sleep {long}")), "", "{way}");
    }
}

/// A use that is in the middle of deferred steps at a signal does that `defer` to
/// its end, however the uses are done: the program that its deferred step waits
/// for is not sent the signal, and the steps after it are done.
#[test]
fn a_signal_in_the_middle_of_the_deferred_steps_of_a_use_lets_that_defer_end() {
    for way in WAYS {
        let scratch = Scratch::new(&format!("in-defer-{way}"));
        let script = scratch.file(
            "script.cotl",
            &r#"action main() {
  defer { out.print "left main" }
  _work n each n in [1, 2] parallel 2
  out.print "never"
}

action _work(n: int) {
  defer { out.print f"last {n}" }
  defer {
    proc.run ["sh", "-c", "echo began > \"$1/began-$2\"; sleep 1; echo cleaned $2", "sh", "UNDER", f"{n}"]
    out.print f"after {n}"
  }
  out.print f"body {n}"
}
"#
            .replace("UNDER", scratch.path()),
        );
        let tool = cotl()
            .arg("run")
            .args(["--parallel", way])
            .arg(&script)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .started();
        // Both uses are in their `defer`, and wait for its program.
        let began = Instant::now();
        let there = |n: u8| scratch.0.join(format!("began-{n}")).exists();
        while !(there(1) && there(2)) {
            assert!(
                began.elapsed() < Duration::from_secs(30),
                "{way}: no use came to its `defer`"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(100));
        let sent = Command::new("kill")
            .args(["-INT", &tool.id().to_string()])
            .status()
            .unwrap();
        assert!(sent.success());
        let ended = tool.ended();
        assert_eq!(ended.status.code(), Some(130), "{way}: {}", err(&ended));
        let said = out(&ended);
        let mut lines: Vec<&str> = said.lines().collect();
        // The uses first, in whatever order, and then the action that waited for them.
        assert_eq!(lines.pop(), Some("left main"), "{way}: {said}");
        lines.sort_unstable();
        let all = [
            "after 1",
            "after 2",
            "body 1",
            "body 2",
            "cleaned 1",
            "cleaned 2",
            "last 1",
            "last 2",
        ];
        assert_eq!(lines, all, "{way}");
        assert_eq!(err(&ended), "", "{way}");
    }
}

/// Starts the tool on a script, and sends it INT so long after this file is there.
/// What is given back is how it ended, and how long that took from the signal.
fn interrupted_once_there(
    way: &str,
    script: &str,
    there: &std::path::Path,
    after: Duration,
) -> (Output, Duration) {
    let mut tool = cotl()
        .arg("run")
        .args(["--parallel", way])
        .arg(script)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .started();
    let began = Instant::now();
    while !there.exists() {
        if began.elapsed() > Duration::from_secs(30) {
            let _ = tool.kill();
            panic!("{way}: the run did not come to write {there:?}");
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    std::thread::sleep(after);
    let sent = Command::new("kill")
        .args(["-INT", &tool.id().to_string()])
        .status()
        .unwrap();
    assert!(sent.success());
    let sent = Instant::now();
    let ended = tool.ended();
    (ended, sent.elapsed())
}

/// What a deferred step asks with `parallel` of an action of a pack is done by the
/// loop of the run, and by no thread: a thread that is told of the end of the run
/// begins nothing more, and the `defer` is done to its end.
#[test]
fn a_call_with_parallel_in_a_defer_is_done_to_its_end_at_a_signal() {
    for way in WAYS {
        let scratch = Scratch::new(&format!("defer-each-{way}"));
        let script = scratch.file(
            "script.cotl",
            &r#"action main() {
  defer {
    file.write f"UNDER/left-{n}" text="" each n in range(2000) parallel 8
    out.print "left main"
  }
  out.print "body"
}
"#
            .replace("UNDER", scratch.path()),
        );
        let first = scratch.0.join("left-0");
        let (ended, took) = interrupted_once_there(way, &script, &first, Duration::ZERO);
        assert_eq!(ended.status.code(), Some(130), "{way}: {}", err(&ended));
        assert_eq!(out(&ended), "body\nleft main\n", "{way}");
        assert_eq!(err(&ended), "", "{way}");
        let left = std::fs::read_dir(&scratch.0).unwrap().count();
        // Each of the files, and the script. The deferred steps have 15 s for them.
        assert_eq!(left, 2001, "{way}");
        assert!(took < Duration::from_secs(10), "{way}: {took:?}");
    }
}

/// A signal that comes as the run hands a use to those that do the uses: no thread
/// has that use yet, and the run awaits it. It is answered as ended with the run,
/// and the deferred steps of the run are done. The signal is sent at a time that
/// differs from try to try, since the run hands uses over all the time.
#[test]
fn a_use_that_is_in_hand_at_a_signal_is_ended_with_the_run() {
    let scratch = Scratch::new("in-hand");
    let script = scratch.file(
        "script.cotl",
        &r#"action main() {
  defer { out.print "tidied" }
  file.write "UNDER/began" text=""
  while true {
    _noop n each n in [1, 2] parallel 2
  }
}

action _noop(n: int) {
}
"#
        .replace("UNDER", scratch.path()),
    );
    let began = scratch.0.join("began");
    for way in ["threads", "processes"] {
        for try_ in 0..8_u64 {
            let _ = std::fs::remove_file(&began);
            let after = Duration::from_micros(20_000 + try_ * 7_300);
            let (ended, took) = interrupted_once_there(way, &script, &began, after);
            assert_eq!(
                ended.status.code(),
                Some(130),
                "{way} {try_}: {}",
                err(&ended)
            );
            assert_eq!(out(&ended), "tidied\n", "{way} {try_}");
            assert_eq!(err(&ended), "", "{way} {try_}");
            assert!(took < Duration::from_secs(4), "{way} {try_}: {took:?}");
        }
    }
}

#[test]
fn a_second_signal_after_a_while_ends_the_run_and_tidies() {
    let scratch = Scratch::new("second");
    let under = scratch.path();
    // The uses put off steps that take long. The first signal ends the uses, which
    // do those steps; one more signal, more than two seconds later, gives them up.
    // The run still ends as a run does: what it made for a while is removed.
    let long = own_time(32);
    let script = scratch.file(
        "script.cotl",
        &format!(
            r#"action main() {{
  file.temp under="{under}" prefix="main-" as mine
  _work n each n in [1, 2] parallel 2
}}

action _work(n: int) {{
  file.temp under="{under}" prefix="use-" as mine
  defer {{ proc.run ["sleep", "{long}"] }}
  wait 100s
}}
"#
        ),
    );
    for way in WAYS {
        let (ended, took) = interrupted(&["--parallel", way], &script, &[500, 3000]);
        assert_eq!(ended.status.code(), Some(130), "{way}: {}", err(&ended));
        assert!(took >= Duration::from_millis(2900), "{way}: {took:?}");
        assert!(took < Duration::from_secs(6), "{way}: {took:?}");
        assert_eq!(running(&format!("sleep {long}")), "", "{way}");
        let left: Vec<String> = std::fs::read_dir(&scratch.0)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name != "script.cotl")
            .collect();
        assert_eq!(left, Vec::<String>::new(), "{way}");
    }
}

#[test]
fn an_output_that_nobody_reads_ends_the_uses_as_pipe_would() {
    let scratch = Scratch::new("pipe");
    let marker = scratch.0.join("tidied");
    let script = scratch.file(
        "script.cotl",
        &format!(
            r#"action main() {{
  defer {{ file.write "{}" text="main" append=true }}
  _say n each n in range(4) parallel 4
}}

action _say(n: int) {{
  for k in range(50000) {{ out.print f"{{n}} {{k}}" }}
}}
"#,
            marker.display()
        ),
    );
    for way in WAYS {
        let _ = std::fs::remove_file(&marker);
        let mut tool = cotl()
            .args(["run", "--parallel", way, &script])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .started();
        let head = Command::new("head")
            .args(["-n", "1"])
            .stdin(Stdio::from(tool.stdout.take().unwrap()))
            .stdout(Stdio::piped())
            .started();
        let first = head.ended();
        let ended = tool.ended();
        assert!(
            String::from_utf8_lossy(&first.stdout).ends_with(" 0\n"),
            "{way}"
        );
        assert_eq!(ended.status.code(), Some(141), "{way}: {}", err(&ended));
        assert_eq!(err(&ended), "", "{way}");
        assert_eq!(std::fs::read_to_string(&marker).unwrap(), "main", "{way}");
    }
}

#[test]
fn a_use_reads_and_writes_files_and_the_lines_of_a_file() {
    let scratch = Scratch::new("files");
    let under = scratch.path();
    for n in 0..6 {
        let lines: String = (0..1000).map(|k| format!("{}\n", n * 1000 + k)).collect();
        scratch.file(&format!("in-{n}.txt"), &lines);
    }
    let script = scratch.file(
        "script.cotl",
        &format!(
            r#"action main() {{
  _sum path each path in sort(file.glob("{under}/in-*.txt")) parallel 6 as sums
  out.print json.text(sums)
}}

action _sum(path) {{
  let sum = 0
  for line in file.lines(path) {{ set sum += int(line) }}
  file.write f"{{path}}.sum" text=text(sum)
  return int(file.read(f"{{path}}.sum"))
}}
"#
        ),
    );
    for way in WAYS {
        let ended = run(&["--parallel", way], &script, &[]);
        assert_eq!(ended.status.code(), Some(0), "{way}: {}", err(&ended));
        assert_eq!(
            out(&ended),
            "[499500, 1499500, 2499500, 3499500, 4499500, 5499500]\n",
            "{way}"
        );
    }
}

#[test]
fn each_line_that_the_uses_print_is_whole() {
    let scratch = Scratch::new("lines");
    let script = scratch.file(
        "script.cotl",
        r#"action main() {
  _say n each n in range(8) parallel 8
}

action _say(n: int) {
  let line = ""
  for k in range(200) { set line += text(n) }
  for k in range(500) { out.print line }
}
"#,
    );
    let ended = run(&[], &script, &[]);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    let said = out(&ended);
    let mut counts = [0; 8];
    for line in said.lines() {
        let digit = line.as_bytes()[0];
        assert!(
            line.len() == 200 && line.bytes().all(|byte| byte == digit),
            "{line}"
        );
        counts[(digit - b'0') as usize] += 1;
    }
    assert_eq!(counts, [500; 8]);
}

#[test]
fn a_call_with_parallel_that_reaches_the_input_is_refused_with_its_fix() {
    let scratch = Scratch::new("refused");
    let script = scratch.file(
        "script.cotl",
        r#"action main() {
  _ask q each q in ["a", "b"] parallel 2 as answers
  proc.start ["true"] as one
  _wait one each n in [1] parallel 1
}

action _ask(q) {
  return q + script.input
}

action _wait(program: record) {
  proc.wait program
}
"#,
    );
    let ended = run(&[], &script, &[]);
    assert_eq!(ended.status.code(), Some(2));
    assert_eq!(out(&ended), "");
    let told = err(&ended);
    assert!(
        told.contains(
            ":2:31: error not_here: the action `_ask` uses the fact `script.input`, which is of the run: the uses of a call with `parallel` are apart from the run\n"
        ),
        "{told}"
    );
    assert!(
        told.contains(
            ":4:27: error not_here: the action `_wait` uses the action `proc.wait`, which is of the run"
        ),
        "{told}"
    );
    assert_eq!(told.matches("fix: concurrent").count(), 2, "{told}");

    // With the fix, the uses take turns in the run, and have what is of the run.
    let fixed = std::fs::read_to_string(&script)
        .unwrap()
        .replace("parallel", "concurrent");
    let script = scratch.file("fixed.cotl", &fixed);
    let ended = cotl().args(["run", &script]).ended();
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
}

#[test]
fn the_way_is_one_of_those_that_the_tool_names() {
    let scratch = Scratch::new("way");
    let script = scratch.file("script.cotl", "action main() {\n}\n");
    let ended = run(&["--parallel", "many"], &script, &[]);
    assert_eq!(ended.status.code(), Some(2));
    assert!(err(&ended).starts_with("cotl run: --parallel takes threads, processes or turns\n"));
}

#[test]
fn the_entry_of_a_process_that_does_uses_is_no_command_for_a_person() {
    // The standard input is a file, a pipe or a terminal there, and no socket of a
    // host: the tool says so and ends, where it would wait for a frame.
    for input in [Stdio::null(), Stdio::piped()] {
        let ended = cotl().args(["run", "--serve"]).ended_reading(input);
        assert_eq!(ended.status.code(), Some(2));
        assert!(
            err(&ended).starts_with("cotl run: --serve is what"),
            "{}",
            err(&ended)
        );
    }
}

#[test]
fn an_action_of_a_pack_that_takes_a_while_is_done_by_the_threads() {
    let scratch = Scratch::new("pack");
    let under = scratch.path();
    for n in 0..12 {
        scratch.file(&format!("in-{n}.txt"), &format!("piece {n}\n"));
    }
    let script = scratch.file(
        "script.cotl",
        &format!(
            r#"action main() {{
  let names = sort(file.glob("{under}/in-*.txt"))
  file.copy path to=f"{{path}}.copy" each path in names parallel 8
  file.write f"{{path}}.note" text=f"of {{path}}" each path in names parallel 8
  file.remove path each path in names parallel 8
  out.print text(len(file.glob("{under}/in-*.txt")))
  out.print text(len(file.glob("{under}/in-*.txt.copy")))
  out.print file.read("{under}/in-7.txt.copy") end=""
  out.print file.read("{under}/in-7.txt.note")
  # The earliest that fails is the failure of the step, and a deferred step that
  # uses such an action is done when the run is being ended.
  defer {{ file.remove f"{under}/in-{{n}}.txt.note" each n in range(12) parallel 4 }}
  file.copy f"{under}/none-{{n}}" to=f"{under}/out-{{n}}" each n in range(6) parallel 6 else {{
    out.print failed.message
  }}
}}
"#
        ),
    );
    for way in WAYS {
        for n in 0..12 {
            scratch.file(&format!("in-{n}.txt"), &format!("piece {n}\n"));
        }
        let ended = run(&["--parallel", way], &script, &[]);
        assert_eq!(ended.status.code(), Some(0), "{way}: {}", err(&ended));
        let said = out(&ended);
        let lines: Vec<&str> = said.lines().collect();
        assert_eq!(
            lines[..4],
            ["0", "12", "piece 7", &format!("of {under}/in-7.txt")],
            "{way}"
        );
        assert_eq!(lines[4], format!("{under}/none-0 is not there"), "{way}");
        let notes = std::fs::read_dir(&scratch.0)
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().ends_with(".note"))
            .count();
        assert_eq!(notes, 0, "{way}");
    }
}

#[test]
fn a_signal_ends_a_run_whose_threads_do_actions_of_a_pack() {
    let scratch = Scratch::new("packsignal");
    let under = scratch.path();
    let fifo = scratch.0.join("pipe");
    let made = Command::new("mkfifo").arg(&fifo).status().unwrap();
    assert!(made.success());
    // The threads write files while the run waits for a program. At the signal the
    // deferred step is done, by the loop, and what the threads still do is let go.
    let long = own_time(33);
    let script = scratch.file(
        "script.cotl",
        &format!(
            r#"action main() {{
  defer {{ file.write f"{under}/left-{{n}}" text="x" each n in range(3) parallel 3 }}
  _work n each n in range(2) concurrent 2
}}

action _work(n: int) {{
  if n == 0 {{ proc.run ["sleep", "{long}"] }}
  file.write f"{under}/made-{{k}}" text="y" each k in range(2000) parallel 8
  wait 100s
}}
"#
        ),
    );
    let (ended, took) = interrupted(&[], &script, &[600]);
    assert_eq!(ended.status.code(), Some(130), "{}", err(&ended));
    assert_eq!(err(&ended), "");
    assert!(took < Duration::from_secs(4), "{took:?}");
    assert_eq!(running(&format!("sleep {long}")), "");
    for n in 0..3 {
        assert!(scratch.0.join(format!("left-{n}")).exists(), "left-{n}");
    }
}

#[test]
fn a_signal_ends_a_run_that_computes_while_threads_do_actions_of_a_pack() {
    let scratch = Scratch::new("packcomputes");
    let under = scratch.path();
    let from = scratch.0.join("from");
    std::fs::create_dir_all(&from).unwrap();
    for n in 0..3000 {
        std::fs::write(from.join(format!("f{n}")), "x".repeat(200)).unwrap();
    }
    // One use computes without end, and the other asks for more copies of a folder
    // than go on at a time. At the signal the run finds the word itself: the copies
    // that were not begun are given up, as a program is, and each use does what it
    // put off.
    let script = scratch.file(
        "script.cotl",
        &format!(
            r#"action main() {{
  _side k each k in [1, 0] concurrent 2
}}

action _side(k: int) {{
  defer {{ file.write f"{under}/left-{{k}}" text="x" }}
  if k == 0 {{ while true {{ }} }}
  file.copy "{under}/from" to=f"{under}/to-{{n}}" each n in range(64) parallel 16
}}
"#
        ),
    );
    for way in ["threads", "processes"] {
        let (ended, took) = interrupted(&["--parallel", way], &script, &[400]);
        assert_eq!(ended.status.code(), Some(130), "{way}: {}", err(&ended));
        assert_eq!(err(&ended), "", "{way}");
        assert!(took < Duration::from_secs(8), "{way}: {took:?}");
        for k in 0..2 {
            let left = scratch.0.join(format!("left-{k}"));
            assert!(left.exists(), "{way}: left-{k}");
            std::fs::remove_file(left).unwrap();
        }
        // Not every copy was begun, so some were given up.
        let begun = (0..64)
            .filter(|n| scratch.0.join(format!("to-{n}")).exists())
            .count();
        assert!(begun < 64, "{way}: every copy was begun");
        for n in 0..64 {
            let _ = std::fs::remove_dir_all(scratch.0.join(format!("to-{n}")));
        }
    }
}

#[test]
fn a_process_that_ends_by_a_fault_fails_its_use_and_not_the_run() {
    let scratch = Scratch::new("fault");
    // A use ends the program that does it, as a fault would.
    let script = scratch.file(
        "script.cotl",
        r#"action main() {
  _work n each n in [1, 2, 3] parallel 3 as got else {
    out.print f"{failed.code}: {failed.message}"
  }
  _work n each n in [4, 5] parallel 2 as more
  out.print json.text(more)
}

action _work(n: int) {
  if n == 2 { proc.run ["sh", "-c", "kill -9 $PPID"] }
  return n
}
"#,
    );
    let ended = run(&["--parallel", "processes"], &script, &[]);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(
        out(&ended),
        "lost: the process that did a use of a call with `parallel` ended before it told how the use ended\n[4, 5]\n"
    );
    // A thread is of the host, which ends with it.
    use std::os::unix::process::ExitStatusExt;
    let ended = run(&["--parallel", "threads"], &script, &[]);
    assert_eq!(ended.status.signal(), Some(9));
}

#[test]
fn the_processes_are_no_more_than_the_call_says_and_stay() {
    let scratch = Scratch::new("processes");
    let script = scratch.file(
        "script.cotl",
        r#"action main() {
  _who n each n in range(30) parallel 3 as first
  _who n each n in range(30) parallel 3 as second
  out.print join(sort(unique(first)), " ")
  out.print join(sort(unique(second)), " ")
  proc.read ["sh", "-c", "echo $PPID"] as host
  out.print host
}

action _who(n: int) {
  proc.read ["sh", "-c", "echo $PPID"] as mine
  return mine
}
"#,
    );
    let ended = run(&["--parallel", "processes"], &script, &[]);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    let said = out(&ended);
    let lines: Vec<&str> = said.lines().collect();
    let first: Vec<&str> = lines[0].split(' ').collect();
    // As many processes as uses go on at a time, each another than the host, and
    // the second call has those of the first.
    assert_eq!(first.len(), 3, "{said}");
    assert!(!first.contains(&lines[2]), "{said}");
    assert_eq!(lines[0], lines[1], "{said}");
    for way in ["threads", "turns"] {
        let ended = run(&["--parallel", way], &script, &[]);
        let said = out(&ended);
        let lines: Vec<&str> = said.lines().collect();
        assert_eq!((lines[0], lines[1]), (lines[2], lines[2]), "{way}: {said}");
    }
}

/// A process that does a use is of its host: a `proc.stop_pid` there ends neither.
#[test]
fn a_use_ends_neither_its_process_nor_the_host_of_that() {
    let scratch = Scratch::new("stop-pid-apart");
    let script = scratch.file(
        "script.cotl",
        r#"action main() {
  proc.read ["sh", "-c", "echo $PPID"] as host
  _stops n host=int(host) each n in [1, 2] parallel 2 as said
  out.print line each line in unique(said)
}

action _stops(n: int, host: int) {
  proc.read ["sh", "-c", "echo $PPID"] as mine
  for pid in [int(mine), host] {
    proc.stop_pid pid else {
      if not (failed.message ends "is this host itself") { return failed.message }
      continue
    }
    return "it was sent a signal"
  }
  return "neither"
}
"#,
    );
    for way in WAYS {
        let ended = run(&["--parallel", way], &script, &[]);
        assert_eq!(out(&ended), "neither\n", "{way}: {}", err(&ended));
    }
}

#[test]
fn a_process_whose_host_is_gone_ends_its_use_and_itself() {
    let scratch = Scratch::new("gone");
    let under = scratch.path();
    let script = scratch.file(
        "script.cotl",
        &format!(
            r#"action main() {{
  _work n each n in [1, 2] parallel 2
}}

action _work(n: int) {{
  defer {{ file.write f"{under}/left-{{n}}" text="x" }}
  proc.read ["sh", "-c", "echo $PPID"] as mine
  file.write f"{under}/pid-{{n}}" text=mine
  if n == 1 {{ while true {{ }} }}
  wait 100s
}}
"#
        ),
    );
    let mut tool = cotl()
        .args(["run", "--parallel", "processes", &script])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .started();
    let pids = [scratch.0.join("pid-1"), scratch.0.join("pid-2")];
    let began = Instant::now();
    while !pids.iter().all(|pid| pid.exists()) {
        assert!(
            began.elapsed() < Duration::from_secs(10),
            "the uses did not begin"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(100));
    let pids: Vec<String> = pids
        .iter()
        .map(|pid| std::fs::read_to_string(pid).unwrap())
        .collect();
    // The host ends as nothing can make it tidy: its processes are told nothing.
    tool.kill().unwrap();
    tool.status();
    // Each hears that the host is gone, ends its use with what the use put off,
    // the one that computes as well as the one that waits, and ends.
    // Signal 0 asks whether a process is there, and sends nothing.
    let lives = |pid: &str| {
        Command::new("kill")
            .args(["-0", pid.trim()])
            .stderr(Stdio::null())
            .status()
            .unwrap()
            .success()
    };
    let began = Instant::now();
    while pids.iter().any(|pid| lives(pid)) {
        assert!(
            began.elapsed() < Duration::from_secs(10),
            "a process lives on: {pids:?}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    for n in [1, 2] {
        assert!(scratch.0.join(format!("left-{n}")).exists(), "left-{n}");
    }
}

//! `cotl run` as a person starts it: scripts are run by the tool itself, and what is
//! looked at is what a shell would see, the status, the output and the standard error.
//!
//! The rows of the table "How a run ends" of RFC 0018 are run here. Each test names
//! the row by its steps, and the row must stand in the specification as it is written
//! here, so that the two cannot part unseen.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

mod common;

#[cfg(target_os = "linux")]
use common::command;
use common::{Starts, nothing_reads, own_time, running};

const RFC_0018: &str =
    include_str!("../../docs/en/rfcs/0018-cotl-run-a-host-for-everyday-scripts.md");
const RFC_0017: &str = include_str!("../../docs/en/rfcs/0017-a-language-for-rules-and-steps.md");

/// A folder of one test, which is removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let folder = common::temp_dir().join(format!("cotl-run-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("the folder is made");
        Self(folder)
    }

    /// Writes a script whose `main` has these steps, and gives its path.
    fn script(&self, steps: &str) -> String {
        self.file("script.cotl", &format!("action main() {{\n  {steps}\n}}\n"))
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

fn run(script: &str, words: &[&str]) -> Output {
    cotl().arg("run").arg(script).args(words).ended()
}

fn out(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn err(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// A use that goes through a stream which has always one more line leaves the uses beside it
/// their turns: a time that has come and a program that has ended are seen to meanwhile.
#[test]
fn a_long_stream_leaves_the_uses_beside_it_their_turns() {
    let scratch = Scratch::new("long-stream");
    let lines = scratch.file("lines.txt", &"a line of the file\n".repeat(400_000));
    for (name, step) in [("time", "wait 1ms"), ("program", "proc.run [\"true\"]")] {
        for print in ["", "  out.print \"\"\n"] {
            let text = format!(
                "action _reads() {{\n  let n = 0\n  for line in file.lines(\"{lines}\") {{\n    \
                   set n += 1\n    if n % 200000 == 0 {{ out.print f\"read {{n}}\" }}\n  }}\n}}\n\
                 action _waits() {{\n  {step}\n  out.print \"waited\"\n}}\n\
                 action _one(k: int) {{\n  if k == 0 {{ _reads }} else {{ _waits }}\n}}\n\
                 action main() {{\n{print}  _one k each k in [0, 1] concurrent 2\n}}\n"
            );
            let script = scratch.file(&format!("{name}.cotl"), &text);
            let output = run(&script, &[]);
            let said = out(&output);
            let at = |word: &str| said.find(word).unwrap_or_else(|| panic!("{said}"));
            assert!(at("waited") < at("read 400000"), "{name}: {said}");
        }
    }
}

/// A run that waits first after a stream whose elements were all at hand has the answers that
/// are made already, however many elements there were.
#[test]
fn a_run_has_its_answers_after_a_stream_of_any_length() {
    let scratch = Scratch::new("answers-after-stream");
    let script = scratch.file(
        "main.cotl",
        r#"action _two(n: int) { return n * 2 }
action _apart() {
  _two n each n in [1, 2, 3] parallel 3 as made
  out.print f"made {text(sum(made))}"
}
action _reads(path: text) {
  let n = 0
  for line in file.lines(path) {
    for i in range(300) { set n += 1 }
  }
  out.print f"read {n}"
}
action _use(k: int, path: text) {
  if k == 0 { _apart } else { _reads path }
}
action main(path: text) {
  _use k path=path each k in [0, 1] concurrent 2
  out.print "done"
}
"#,
    );
    // The host looks at all that the run waits for after a thousand elements.
    for count in [998, 999, 1000] {
        let lines = scratch.file(&format!("{count}.txt"), &"a line\n".repeat(count));
        let output = run(&script, &[&lines]);
        let mut said: Vec<String> = out(&output).lines().map(str::to_owned).collect();
        said.sort();
        let read = format!("read {}", count * 300);
        assert_eq!(said, ["done", "made 12", &read], "{count} lines");
        assert_eq!(output.status.code(), Some(0), "{count} lines");
    }
}

/// Runs the steps of a row of the table as the body of `main`, and gives how the run
/// ended. The row stands in the specification with these steps and this status.
fn row(name: &str, steps: &str, says: &str) -> (Output, Scratch) {
    let cell = steps.replace('|', "\\|");
    assert!(
        RFC_0018.contains(&format!("| `{cell}`")) && RFC_0018.contains(&format!("| {says} |")),
        "the table has no row `{steps}` that says: {says}"
    );
    let scratch = Scratch::new(name);
    let output = run(&scratch.script(steps), &[]);
    (output, scratch)
}

#[test]
fn a_program_that_ends_with_0_ends_the_run_with_0() {
    let (ended, _scratch) = row("true", r#"proc.run ["true"]"#, "0");
    assert_eq!(ended.status.code(), Some(0));
    assert_eq!((out(&ended), err(&ended)), (String::new(), String::new()));
}

#[test]
fn a_program_that_fails_ends_the_run_with_its_status() {
    let (ended, scratch) = row(
        "false",
        r#"proc.run ["false"]"#,
        "1, with a line that names `false`",
    );
    assert_eq!(ended.status.code(), Some(1));
    let script = scratch.0.join("script.cotl");
    assert_eq!(
        err(&ended),
        format!("{}:2: exit: false ended with status 1\n", script.display())
    );

    let (ended, _scratch) = row("seven", r#"proc.run ["sh", "-c", "exit 7"]"#, "7");
    assert_eq!(ended.status.code(), Some(7));
    assert!(err(&ended).ends_with(":2: exit: sh ended with status 7\n"));
}

#[test]
fn a_failure_that_is_taken_and_a_status_that_is_ok_end_with_0() {
    let (ended, _scratch) = row("pass", r#"proc.run ["sh", "-c", "exit 7"] else pass"#, "0");
    assert_eq!((ended.status.code(), err(&ended)), (Some(0), String::new()));
    let (ended, _scratch) = row("ok", r#"proc.run ["sh", "-c", "exit 7"] ok=[0, 7]"#, "0");
    assert_eq!((ended.status.code(), err(&ended)), (Some(0), String::new()));
}

#[test]
fn a_program_that_is_not_there_ends_with_127() {
    let (ended, _scratch) = row(
        "none",
        r#"proc.run ["no-such-program"]"#,
        "127, `no_program`",
    );
    assert_eq!(ended.status.code(), Some(127));
    let told = err(&ended);
    assert!(
        told.contains(":2: no_program: no-such-program cannot be started"),
        "{told}"
    );
    assert_eq!(told.lines().count(), 1);
    // The status is in the failure's result, for a script that takes the failure.
    let (ended, _scratch) = row(
        "none-taken",
        r#"proc.run ["no-such-program"] else { script.fail failed.code status=failed.result.exit_status }"#,
        "127, with the line `no_program`",
    );
    assert_eq!(ended.status.code(), Some(127));
    assert!(err(&ended).ends_with(": no_program\n"), "{}", err(&ended));
    // A path that names nothing is a program that is not there as well.
    let scratch = Scratch::new("none-by-path");
    let ended = run(&scratch.script(r#"proc.run ["./no-such-program"]"#), &[]);
    assert_eq!(ended.status.code(), Some(127));
}

#[test]
fn the_errors_of_a_program_go_into_the_pipe_where_the_step_says_so() {
    let (ended, _scratch) = row(
        "errors-pipe",
        r#"proc.run ["sh", "-c", "echo out; echo err >&2"] pipe=[["tr", "a-z", "A-Z"]] errors="pipe""#,
        "0, and it prints `OUT` and `ERR`",
    );
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(
        (out(&ended), err(&ended)),
        ("OUT\nERR\n".to_owned(), String::new())
    );
    // Without it, the errors of the first program pass the second by.
    let scratch = Scratch::new("errors-shown");
    let ended = run(
        &scratch.script(
            r#"proc.run ["sh", "-c", "echo out; echo err >&2"] pipe=[["tr", "a-z", "A-Z"]]"#,
        ),
        &[],
    );
    assert_eq!(
        (out(&ended), err(&ended)),
        ("OUT\n".to_owned(), "err\n".to_owned())
    );
    // The errors of the last program are shown, and those of each one before it go
    // into the program after it: `proc.read` takes what the last one wrote.
    let scratch = Scratch::new("errors-three");
    let ended = run(
        &scratch.script(
            "proc.read [\"sh\", \"-c\", \"echo a >&2\"] \
             pipe=[[\"sh\", \"-c\", \"cat; echo b >&2\"], [\"sh\", \"-c\", \"cat; echo c >&2\"]] \
             errors=\"pipe\" as text\n  out.print f\"<{text}>\"",
        ),
        &[],
    );
    assert_eq!(
        (out(&ended), err(&ended)),
        ("<a\nb>\n".to_owned(), "c\n".to_owned())
    );
    // A started program has it too.
    let scratch = Scratch::new("errors-started");
    let ended = run(
        &scratch.script(
            "proc.start [\"sh\", \"-c\", \"echo err >&2\"] pipe=[[\"tr\", \"a-z\", \"A-Z\"]] \
             errors=\"pipe\" output=\"read\" as p\n  \
             for line in proc.lines(p) {\n    out.print line\n  }",
        ),
        &[],
    );
    assert_eq!(
        (out(&ended), err(&ended)),
        ("ERR\n".to_owned(), String::new())
    );

    let (ended, _scratch) = row(
        "errors-no-pipe",
        r#"proc.run ["true"] errors="pipe""#,
        "1, `bad_arguments`",
    );
    assert_eq!(ended.status.code(), Some(1));
    assert!(
        err(&ended).contains(":2: bad_arguments: `errors=\"pipe\"` sends what a program writes"),
        "{}",
        err(&ended)
    );
}

/// Runs a script with a bound on the files that the tool has open at a time, and
/// with an end of a pipe as what it reads. The other end comes back with how the
/// run ended.
fn run_with_open_files(script: &str, most: libc::rlim_t) -> (Output, std::io::PipeWriter) {
    use std::os::unix::process::CommandExt;
    let (reads, writes) = std::io::pipe().expect("a pipe");
    let mut tool = cotl();
    tool.args(["run", script]);
    // SAFETY: what runs between the fork and the start of the program calls
    // `setrlimit` alone, a call of the system that reads two numbers of the
    // closure's own and touches no memory of the test.
    unsafe {
        tool.pre_exec(move || {
            let bound = libc::rlimit {
                rlim_cur: most,
                rlim_max: most,
            };
            if libc::setrlimit(libc::RLIMIT_NOFILE, &bound) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let ended = tool.ended_reading(reads);
    // The command holds the end that the tool read from until it is let go.
    drop(tool);
    (ended, writes)
}

#[test]
fn a_step_that_fails_while_its_programs_are_started_leaves_none_of_them() {
    let scratch = Scratch::new("starting");
    // With the errors in the pipe, the host makes the pipe between two programs
    // itself, once the program before them is started: where it may open no file
    // for that, the step fails with a program of its own started. The first program
    // of a step reads what the script reads, so one that runs on holds that.
    let script = scratch.script(
        r#"proc.run ["sleep", "61.98741"] pipe=[["sleep", "61.98742"], ["sleep", "61.98743"]] errors="pipe" within=100ms"#,
    );
    // At which bound the first program starts and the pipe behind it cannot be
    // made is the system's matter and the standard library's. So every bound of a
    // range is run, from one at which the tool cannot begin to those at which the
    // step starts its three programs and is late.
    let no_file_left = format!("(os error {})", libc::EMFILE);
    let (mut short, mut whole) = (0, 0);
    for most in 3..=24 {
        let began = Instant::now();
        let (ended, pipe) = run_with_open_files(&script, most);
        let told = err(&ended);
        assert!(
            nothing_reads(&pipe),
            "with {most} files a program runs on: {told}"
        );
        assert!(
            began.elapsed() < Duration::from_secs(20),
            "with {most} files: {told}"
        );
        short += usize::from(told.contains(&no_file_left));
        whole += usize::from(told.contains(":2: late: "));
    }
    assert!(
        short > 0 && whole > 0,
        "{short} runs had no file left, {whole} started every program"
    );
}

#[test]
fn a_mask_is_of_the_programs_of_its_step_and_a_mode_of_what_the_host_makes() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |path: &std::path::Path| {
        let about = std::fs::metadata(path).expect("what was made is there");
        about.permissions().mode() & 0o7777
    };
    assert!(RFC_0018.contains(
        "| `umask 077` | `mask=\"077\"` on the steps whose programs make files or that write one \
         with `to`, and a mode where the script makes one itself, as `file.mkdir dir mode=\"700\"` |"
    ));
    let scratch = Scratch::new("mask");
    let folder = scratch.0.to_str().unwrap();
    let script = scratch.script(&format!(
        "proc.run [\"sh\", \"-c\", \"echo a > masked; mkdir masked-dir\"] folder=\"{folder}\" mask=\"077\"\n  \
         proc.run [\"sh\", \"-c\", \"echo a > open\"] folder=\"{folder}\" mask=\"000\"\n  \
         proc.run [\"sh\", \"-c\", \"echo a > first; cat\"] folder=\"{folder}\" mask=\"027\" \
         pipe=[[\"sh\", \"-c\", \"cat > second\"]]\n  \
         proc.start [\"sh\", \"-c\", \"echo a > started\"] folder=\"{folder}\" mask=\"177\" as p\n  \
         proc.wait p\n  \
         proc.read [\"sh\", \"-c\", \"echo a > read; umask\"] folder=\"{folder}\" mask=\"0137\" as said\n  \
         out.print said\n  \
         file.mkdir \"{folder}/a/b/private\" mode=\"700\"\n  \
         file.mkdir \"{folder}/shared\" mode=\"750\"\n  \
         file.mkdir \"{folder}/shared\" mode=\"2775\"\n  \
         file.mkdir \"{folder}/made-shared\" mode=\"2775\"\n  \
         file.write \"{folder}/a/b/private/token\" text=\"t\" mode=\"600\"\n  \
         file.write \"{folder}/a/b/private/log\" text=\"l\" append=true mode=\"640\"\n  \
         file.mkdir \"{folder}/r/o\" mode=\"555\"\n  \
         proc.run [\"echo\", \"x\"] to=\"{folder}/to-masked\" mask=\"077\"\n  \
         proc.run [\"echo\", \"x\"] to=\"{folder}/to-open\" mask=\"000\"\n  \
         proc.run [\"echo\", \"x\"] to=\"{folder}/to-added\" append=true mask=\"027\"\n  \
         file.write \"{folder}/to-kept\" text=\"\" mode=\"644\"\n  \
         proc.run [\"echo\", \"x\"] to=\"{folder}/to-kept\" mask=\"077\"\n  \
         proc.start [\"echo\", \"x\"] to=\"{folder}/to-started\" mask=\"077\" as q\n  \
         proc.wait q"
    ));
    let ended = run(&script, &[]);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(out(&ended), "0137\n");
    let at = |name: &str| mode(&scratch.0.join(name));
    assert_eq!((at("masked"), at("masked-dir")), (0o600, 0o700));
    assert_eq!(at("open"), 0o666);
    assert_eq!((at("first"), at("second")), (0o640, 0o640));
    assert_eq!((at("started"), at("read")), (0o600, 0o640));
    // The folder that is named has its mode, and those that were made above it have
    // no more: with a mode that keeps the person from writing, they are the person's
    // to write and to enter all the same.
    assert_eq!(at("a/b/private"), 0o700);
    assert_eq!((at("a"), at("a/b")), (0o700, 0o700));
    assert_eq!(at("r/o"), 0o555);
    assert_eq!((at("r") & 0o700, at("r") & !0o755), (0o700, 0));
    // The file of `to` has the step's mask where the step makes it, also a mask
    // that takes less away than the mask of the one who runs the test.
    assert_eq!(
        (
            at("to-masked"),
            at("to-open"),
            at("to-added"),
            at("to-started")
        ),
        (0o600, 0o666, 0o640, 0o600)
    );
    assert_eq!(at("to-kept"), 0o644);
    assert_eq!(
        std::fs::read_to_string(scratch.0.join("to-kept")).unwrap(),
        "x\n"
    );
    // A folder that was there keeps its mode: it is not the step's.
    assert_eq!(at("shared"), 0o750);
    assert_eq!(at("made-shared"), 0o2775);
    assert_eq!(
        (at("a/b/private/token"), at("a/b/private/log")),
        (0o600, 0o640)
    );

    let (ended, _scratch) = row(
        "mask-wrong",
        r#"proc.run ["true"] mask="1077""#,
        "1, `bad_arguments`: a mask has no more than `\"777\"`",
    );
    assert_eq!(ended.status.code(), Some(1));
    assert!(
        err(&ended).contains(":2: bad_arguments: `mask` is octal digits up to \"777\", as \"077\", and this is \"1077\""),
        "{}",
        err(&ended)
    );
    let scratch = Scratch::new("mode-wrong");
    let ended = run(&scratch.script(r#"file.mkdir "x" mode="rwx""#), &[]);
    assert_eq!(ended.status.code(), Some(1));
    assert!(
        err(&ended).contains(":2: bad_arguments: `mode` is octal digits"),
        "{}",
        err(&ended)
    );
}

/// The number of `kill` among the calls of this architecture.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const KILL: u32 = 62;
/// Those by which the host takes hold of a process that it did not start, and sends it a
/// signal.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const OPEN_PROCESS: u32 = 434;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const SEND_BY_FILE: u32 = 424;

/// Runs a script where the system does not do some of its calls, each with the number of
/// the error that it answers: under a filter, in a sandbox of `bwrap` whose processes are
/// its own and are gone with it. `more` is further words for `bwrap`. Gives nothing on a
/// machine that has no `bwrap` which makes such a sandbox.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn run_without_calls(
    scratch: &Scratch,
    script: &str,
    calls: &[(u32, u32)],
    more: &str,
) -> Option<Output> {
    // A filter of seccomp, each instruction a code, two jumps and a number.
    let mut filter: Vec<(u16, u8, u8, u32)> = vec![
        (0x20, 0, 0, 4),           // the architecture of the call
        (0x15, 1, 0, 0xC000_003E), // another than x86_64: let through
        (0x06, 0, 0, 0x7FFF_0000),
        (0x20, 0, 0, 0), // the number of the call
    ];
    for (call, error) in calls {
        filter.push((0x15, 0, 1, *call));
        filter.push((0x06, 0, 0, 0x0005_0000 | error));
    }
    filter.push((0x06, 0, 0, 0x7FFF_0000)); // let through
    let mut bytes = Vec::new();
    for (code, yes, no, number) in filter {
        bytes.extend(code.to_le_bytes());
        bytes.extend([yes, no]);
        bytes.extend(number.to_le_bytes());
    }
    let path = scratch.0.join("calls.bpf");
    std::fs::write(&path, bytes).expect("the filter is written");
    let sandbox = |words: &[&str]| {
        Command::new("sh")
            .arg("-c")
            .arg(format!("exec bwrap --dev-bind / / {more} --unshare-pid --die-with-parent --seccomp 9 \"$@\" 9< \"$0\""))
            .arg(&path)
            .args(words)
            .ended()
    };
    if !sandbox(&["true"]).status.success() {
        return None;
    }
    Some(sandbox(&[env!("CARGO_BIN_EXE_cotl"), "run", script]))
}

/// Runs a script where the system refuses every signal that the tool sends, as not
/// permitted.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn run_where_no_signal_is_let_through(scratch: &Scratch, script: &str) -> Option<Output> {
    let not_permitted = 1;
    run_without_calls(
        scratch,
        script,
        &[(KILL, not_permitted), (SEND_BY_FILE, not_permitted)],
        "",
    )
}

#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn a_program_that_the_system_keeps_from_the_host_is_named_and_left() {
    assert!(RFC_0018.contains(
        "| Ended as done, and a program that the host was to end runs on, since the system \
         refused the signal | 1 |"
    ));
    let scratch = Scratch::new("refused");
    let runs_on = " runs on: the system does not let this host signal it\n";

    // A `proc.stop` fails at once, and does not wait its five seconds.
    let stop = scratch.file(
        "stop.cotl",
        "action main() {\n  proc.start [\"sleep\", \"30\"] as p\n  proc.stop p\n}\n",
    );
    let begun = Instant::now();
    let Some(ended) = run_where_no_signal_is_let_through(&scratch, &stop) else {
        common::not_run("this machine has no bwrap that makes a sandbox");
        return;
    };
    let said = err(&ended);
    assert_eq!(ended.status.code(), Some(1), "{said}");
    assert!(
        begun.elapsed() < Duration::from_secs(4),
        "{:?}",
        begun.elapsed()
    );
    assert!(
        said.contains(
            "stop.cotl:3: refused: the system does not let this host send sleep a signal, and it runs on\n"
        ),
        "{said}"
    );
    assert!(
        said.contains("stop.cotl: refused: sleep, process ") && said.ends_with(runs_on),
        "{said}"
    );

    // The end of a run does not wait for such a program, names it, and is no 0.
    let end = scratch.file(
        "end.cotl",
        "action main() {\n  proc.start [\"sleep\", \"30\"]\n  out.print \"steps done\"\n}\n",
    );
    let begun = Instant::now();
    let ended = run_where_no_signal_is_let_through(&scratch, &end).expect("as before");
    let said = err(&ended);
    assert_eq!(
        (ended.status.code(), out(&ended).as_str()),
        (Some(1), "steps done\n"),
        "{said}"
    );
    assert!(
        begun.elapsed() < Duration::from_secs(4),
        "{:?}",
        begun.elapsed()
    );
    assert!(
        said.starts_with(&format!("{end}: refused: sleep, process ")) && said.ends_with(runs_on),
        "{said}"
    );
    assert_eq!(said.lines().count(), 1, "{said}");

    // A failure that the script takes is the script's, and the status is still no 0.
    let taken = scratch.file(
        "taken.cotl",
        "action main() {\n  proc.start [\"sleep\", \"30\"] as p\n  proc.stop p else {\n    \
         out.print failed.code\n  }\n}\n",
    );
    let ended = run_where_no_signal_is_let_through(&scratch, &taken).expect("as before");
    let said = err(&ended);
    assert_eq!(
        (ended.status.code(), out(&ended).as_str()),
        (Some(1), "refused\n"),
        "{said}"
    );
    assert_eq!(said.lines().count(), 1, "{said}");

    // A program that ended by itself is ended: nothing is said, where the system
    // would not say of its group either whether a member is left.
    let gone = scratch.file(
        "gone.cotl",
        "action main() {\n  proc.start [\"true\"] as p\n  proc.wait p\n  proc.start [\"true\"]\n  \
         wait 300ms\n  out.print \"steps done\"\n}\n",
    );
    let ended = run_where_no_signal_is_let_through(&scratch, &gone).expect("as before");
    assert_eq!(
        (
            ended.status.code(),
            out(&ended).as_str(),
            err(&ended).as_str()
        ),
        (Some(0), "steps done\n", "")
    );
}

/// In a sandbox whose processes have numbers of their own beside the `/proc` of the
/// machine, the number of a program is there that of another process.
#[test]
#[cfg(target_os = "linux")]
fn a_step_ends_where_the_system_names_processes_by_other_numbers() {
    let scratch = Scratch::new("numbers");
    let script = scratch.file(
        "late.cotl",
        "action main() {\n  proc.run [\"sh\", \"-c\", \"exec sleep 30\"] within=100ms else { out.print failed.code }\n}\n",
    );
    let sandbox = |words: &[&str]| {
        Command::new("bwrap")
            .args(["--dev-bind", "/", "/", "--unshare-pid", "--die-with-parent"])
            .args(words)
            .ended()
    };
    let is_there = Command::new("sh").args(["-c", "command -v bwrap"]).ended();
    if !is_there.status.success() || !sandbox(&["true"]).status.success() {
        common::not_run("this machine has no bwrap that makes a sandbox");
        return;
    }
    // The host waits for no process of the machine to be stopped, which it never sent a
    // signal: that took a second. On a machine with much to do one try may take as long.
    let mut least = Duration::MAX;
    for _ in 0..5 {
        let begun = Instant::now();
        let ended = sandbox(&[env!("CARGO_BIN_EXE_cotl"), "run", &script]);
        assert_eq!(out(&ended), "late\n", "{}", err(&ended));
        least = least.min(begun.elapsed());
        if least < Duration::from_secs(1) {
            return;
        }
    }
    panic!("the quickest try took {least:?}");
}

#[test]
fn a_folder_that_is_not_there_is_named_where_a_program_cannot_be_started() {
    // The system says of such a folder what it says of a program that is not there,
    // and the status is not that of such a program.
    let (ended, _scratch) = row(
        "no-folder",
        r#"proc.run ["true"] folder="no/such/folder""#,
        "1, `no_program`",
    );
    assert_eq!(ended.status.code(), Some(1));
    let told = err(&ended);
    assert!(
        told.contains(":2: no_program: true cannot be started in ")
            && told.contains("no/such/folder: "),
        "{told}"
    );
    assert_eq!(told.lines().count(), 1);
}

#[test]
fn a_program_named_by_a_path_that_is_not_whole_is_taken_from_where_it_starts() {
    use std::os::unix::fs::symlink;
    // Two programs of one name: the one in the folder that the program starts in is the
    // one that is started, as after a `cd`. Links to programs of the system stand for
    // them, and a shell says the first word that it was handed.
    let scratch = Scratch::new("from-folder");
    let sub = scratch.0.join("sub");
    std::fs::create_dir_all(sub.join("bin")).expect("the folders are made");
    symlink("/usr/bin/false", scratch.0.join("tool")).expect("a link is made");
    symlink("/usr/bin/true", sub.join("tool")).expect("a link is made");
    symlink("/bin/sh", sub.join("bin/shell")).expect("a link is made");
    symlink("/bin/sh", scratch.0.join("shell")).expect("a link is made");
    let script = scratch.script(&format!(
        r##"proc.run ["./tool"] folder="{sub}"
  proc.run ["./tool"] folder="sub"
  proc.run ["../tool"] folder="sub/bin"
  proc.read ["bin/shell", "-c", "echo $0 in $(basename \"$PWD\")"] folder="sub" as inner
  out.print inner
  proc.read ["./shell", "-c", "echo $0"] pipe=[["./shell", "-c", "cat; echo $0"]] as outer
  out.print outer
  proc.run ["./tool"] else {{ out.print failed.result.exit_status }}
  proc.run ["./none"] folder="sub" else {{ out.print failed.code }}
  file.write "sub/named.sh" text="#!/bin/sh\necho $0\n" mode="755"
  proc.read ["./named.sh"] folder="sub" as named
  out.print named"##,
        sub = sub.display()
    ));
    let ended = cotl()
        .arg("run")
        .arg(&script)
        .current_dir(&scratch.0)
        .ended();
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    let said = out(&ended);
    let (links, named) = said
        .split_once("no_program\n")
        .expect("the steps before the last");
    assert_eq!(links, "bin/shell in sub\n./shell\n./shell\n1\n");
    // A file that the system starts through its first line is handed its whole path,
    // as one that is found in `PATH` is.
    assert!(
        named.starts_with('/') && named.ends_with("/sub/named.sh\n"),
        "{named}"
    );
}

#[test]
fn a_fail_ends_with_1_or_with_the_status_of_its_record() {
    let (ended, _scratch) = row("fail", r#"fail "no""#, "1, with the line `no`");
    assert_eq!(ended.status.code(), Some(1));
    assert!(err(&ended).ends_with(":2: failed: no\n"), "{}", err(&ended));

    let (ended, _scratch) = row(
        "usage",
        r#"fail {code: "usage", message: "two files are needed", result: {exit_status: 2}}"#,
        "2",
    );
    assert_eq!(ended.status.code(), Some(2));
    assert!(err(&ended).ends_with(":2: usage: two files are needed\n"));
}

#[test]
fn what_file_temp_made_is_gone_when_the_run_has_failed() {
    let scratch = Scratch::new("temp");
    assert!(RFC_0018.contains(
        "| `file.temp dir=true as d`, then `fail \"no\"` | 1, and the folder is not there |"
    ));
    let under = scratch.0.to_str().unwrap();
    let script = scratch.script(&format!(
        "file.temp dir=true under=\"{under}\" prefix=\"made-\" as d\n  \
         file.write path.join([d, \"inside\"]) text=\"x\"\n  \
         file.temp under=\"{under}\" prefix=\"kept-\" keep=true as kept\n  \
         out.print d\n  fail \"no\""
    ));
    let ended = run(&script, &[]);
    assert_eq!(ended.status.code(), Some(1));
    let made = out(&ended);
    let made = made.trim();
    assert!(made.starts_with(&format!("{under}/made-")), "{made}");
    assert!(!std::path::Path::new(made).exists());
    // What was made with `keep` stays.
    let kept: Vec<_> = std::fs::read_dir(&scratch.0)
        .unwrap()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("kept-"))
        .collect();
    assert_eq!(kept.len(), 1);
}

#[test]
fn what_file_temp_makes_is_the_person_s_alone() {
    use std::os::unix::fs::PermissionsExt;
    assert!(
        RFC_0018
            .contains("- **A temporary file** is made with a mode that only the person can read.")
    );
    let scratch = Scratch::new("temp-mode");
    let under = scratch.0.to_str().unwrap();
    let script = scratch.script(&format!(
        "file.temp under=\"{under}\" prefix=\"file-\" keep=true as f\n  \
         file.temp dir=true under=\"{under}\" prefix=\"dir-\" keep=true as d\n  \
         out.print f\n  out.print d"
    ));
    let ended = run(&script, &[]);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    let modes: Vec<u32> = out(&ended)
        .lines()
        .map(|path| {
            let made = std::fs::metadata(path).expect("what was made is there");
            made.permissions().mode() & 0o777
        })
        .collect();
    assert_eq!(modes, [0o600, 0o700]);
}

#[test]
fn a_text_with_values_for_a_shell_is_an_error_of_the_file() {
    assert!(RFC_0018.contains("is an error when the file is read, `shell_placeholder`"));
    let scratch = Scratch::new("shell");
    let made = scratch.0.join("made");
    // In `command`, and in a command of `pipe`: the file is not run, and nothing of it
    // is done.
    for step in [
        r#"proc.run ["sh", "-c", f"grep {script.cwd} notes"]"#,
        r#"proc.read ["cat"] pipe=[["bash", "-c", f"grep {script.cwd}"]] as text"#,
        r#"proc.start ["cat"] pipe=[["true"], ["zsh", "-c", f"grep {script.cwd}"]] as program"#,
    ] {
        let script = scratch.script(&format!(
            "file.write \"{}\" text=\"x\"\n  {step}",
            made.display()
        ));
        let ended = run(&script, &[]);
        assert_eq!(ended.status.code(), Some(2), "{step}");
        let said = format!("{}{}", out(&ended), err(&ended));
        assert!(
            said.contains(": error shell_placeholder: "),
            "{step}: {said}"
        );
        assert!(
            said.contains("hint: hand the value over as an argument of its own: ["),
            "{step}: {said}"
        );
        assert!(!made.exists(), "{step}");
    }
    // The value as an argument of its own reaches the shell as one word, whatever it
    // holds.
    let script = scratch.file(
        "words.cotl",
        "action main(word) {\n  proc.run [\"sh\", \"-c\", \"printf '%s\\\\n' \\\"$1\\\"\", \"sh\", word]\n}\n",
    );
    let ended = run(&script, &["a b; echo no"]);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(out(&ended), "a b; echo no\n");
}

#[test]
fn a_program_before_the_last_that_pipe_ended_is_no_failure() {
    let (ended, _scratch) = row(
        "yes",
        r#"proc.run ["yes"] pipe=[["head", "-n", "1"]]"#,
        "0, though the signal PIPE ended `yes`",
    );
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(out(&ended), "y\n");
}

#[test]
fn a_program_that_a_signal_ended_ends_the_run_with_128_and_its_number() {
    let (ended, _scratch) = row(
        "term",
        r#"proc.run ["sh", "-c", "kill -TERM $$"]"#,
        "143, with a line that names `sh`",
    );
    assert_eq!(ended.status.code(), Some(143));
    assert!(err(&ended).ends_with(":2: signal: sh was ended by the signal TERM\n"));
}

#[test]
fn an_output_that_nobody_reads_ends_the_run_as_pipe_would() {
    assert!(RFC_0018.contains(
        "| `for n in range(50000) { out.print n }`, with `head -n 1` reading its output | 141, and nothing on the standard error |"
    ));
    let scratch = Scratch::new("pipe");
    let script = scratch.script("for n in range(50000) { out.print n }");
    let mut tool = cotl()
        .args(["run", &script])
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
    assert_eq!(String::from_utf8_lossy(&first.stdout), "0\n");
    assert_eq!(ended.status.code(), Some(141));
    assert_eq!(err(&ended), "");
}

#[test]
fn of_uses_side_by_side_the_earliest_that_failed_gives_the_status() {
    let (ended, _scratch) = row(
        "each",
        r#"proc.run ["sh", "-c", "exit $1", "sh", text(n)] each n in [0, 3, 5] parallel 3"#,
        "3: the failure of the earliest element that failed",
    );
    assert_eq!(ended.status.code(), Some(3), "{}", err(&ended));
}

/// Starts the tool on a script and sends it a signal, a while after it takes one. What is
/// given back is how it ended, and how long that took from then.
fn signalled(script: &str, signal: &str, after: Duration) -> (Output, Duration) {
    let tool = cotl()
        .args(["run", script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .started();
    common::takes_signals(tool.id());
    let began = Instant::now();
    std::thread::sleep(after);
    let sent = Command::new("kill")
        .args([&format!("-{signal}"), &tool.id().to_string()])
        .status()
        .unwrap();
    assert!(sent.success());
    let ended = tool.ended();
    (ended, began.elapsed())
}

#[test]
fn a_signal_ends_a_run_that_waits() {
    assert!(RFC_0018.contains("| `wait 10s`, and INT after 1 s | 130 |"));
    let scratch = Scratch::new("int");
    let script = scratch.script("wait 10s");
    let (ended, took) = signalled(&script, "INT", Duration::from_millis(300));
    assert_eq!(ended.status.code(), Some(130));
    assert_eq!(err(&ended), "");
    assert!(took < Duration::from_secs(5), "{took:?}");

    // The deferred steps are done first, and TERM is 143.
    let marker = scratch.0.join("tidied");
    let script = scratch.script(&format!(
        "defer {{ file.write \"{}\" text=\"done\" }}\n  wait 10s",
        marker.display()
    ));
    let (ended, took) = signalled(&script, "TERM", Duration::from_millis(300));
    assert_eq!(ended.status.code(), Some(143));
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "done");
    assert!(took < Duration::from_secs(5), "{took:?}");
}

/// Starts the tool on a script and sends it INT at each of the times, counted from when it
/// takes signals. What is given back is how it ended, and how long that took from then.
fn interrupted(script: &str, at: &[u64]) -> (Output, Duration) {
    let tool = cotl()
        .args(["run", script])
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
            .args(["-INT", &tool.id().to_string()])
            .status()
            .unwrap();
        assert!(sent.success());
    }
    let ended = tool.ended();
    (ended, began.elapsed())
}

#[test]
fn a_signal_ends_a_run_that_computes() {
    assert!(RFC_0018.contains("| `while true { }`, and INT after 1 s | 130 |"));
    let scratch = Scratch::new("busy");
    let (ended, took) = interrupted(&scratch.script("while true { }"), &[300]);
    assert_eq!(ended.status.code(), Some(130));
    assert_eq!((out(&ended), err(&ended)), (String::new(), String::new()));
    assert!(took < Duration::from_secs(3), "{took:?}");

    // The deferred steps are done, what was started is ended, and what was made for
    // a while is removed. No `else` and no `??` takes the end of the run.
    let under = scratch.0.to_str().unwrap();
    let long = own_time(41);
    let script = scratch.file(
        "tidy.cotl",
        &format!(
            r#"fn spin() {{ while true {{ }} }}

action main() {{
  defer {{ out.print "tidied" }}
  file.temp under="{under}" prefix="made-" as made
  proc.start ["sleep", "{long}"]
  _spins else {{ out.print "taken" }}
  out.print "never"
}}

action _spins() {{
  defer {{ out.print "left" }}
  out.print text(spin() ?? "caught")
}}
"#
        ),
    );
    let (ended, took) = interrupted(&script, &[300]);
    assert_eq!(ended.status.code(), Some(130), "{}", err(&ended));
    assert_eq!(
        (out(&ended), err(&ended)),
        ("left\ntidied\n".into(), String::new())
    );
    assert!(took < Duration::from_secs(3), "{took:?}");
    assert_eq!(running(&format!("sleep {long}")), "");
    let made = std::fs::read_dir(&scratch.0).unwrap().flatten();
    let made: Vec<_> = made
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("made-"))
        .collect();
    assert!(made.is_empty(), "{made:?}");

    // A second signal ends the deferred steps, where they compute as well: those
    // that are left are not done, and the run's end is as ever.
    let long = own_time(42);
    let script = scratch.script(
        &"defer { out.print \"outer\" }\n  \
          defer { while true { } }\n  \
          defer { out.print \"inner\" }\n  \
          proc.start [\"sleep\", \"LONG\"]\n  \
          while true { }"
            .replace("LONG", &long),
    );
    let (ended, took) = interrupted(&script, &[300, 600]);
    assert_eq!(ended.status.code(), Some(130), "{}", err(&ended));
    assert_eq!(
        (out(&ended), err(&ended)),
        ("inner\n".into(), String::new())
    );
    assert!(took < Duration::from_secs(3), "{took:?}");
    assert_eq!(running(&format!("sleep {long}")), "");

    // A deferred step that reads a fact of the host before it asks the host for
    // anything is done as any other: the signal that ended the run has not been
    // taken by the host's loop yet, and ends nothing a second time.
    for (reads, gives) in [
        ("len(file.glob(\"*.none\"))", "0"),
        ("len(file.sha256(script.path))", "64"),
        ("len(script.input)", "0"),
    ] {
        let script = scratch.script(&format!(
            "defer {{ out.print \"outer\" }}\n  \
             defer {{\n    let read = {reads}\n    out.print read\n  }}\n  \
             while true {{ }}"
        ));
        let (ended, took) = interrupted(&script, &[300]);
        assert_eq!(ended.status.code(), Some(130), "{reads}: {}", err(&ended));
        assert_eq!(
            (out(&ended), err(&ended)),
            (format!("{gives}\nouter\n"), String::new()),
            "{reads}"
        );
        assert!(took < Duration::from_secs(3), "{reads}: {took:?}");
    }

    // Of uses side by side, the one that computes is ended, and so is the program
    // that another waits for.
    let long = own_time(43);
    let script = scratch.file(
        "beside.cotl",
        &r#"action main() {
  _work n each n in [1, 2] parallel 2
}

action _work(n: int) {
  defer { out.print f"left {n}" }
  if n == 2 { while true { } }
  proc.run ["sleep", "LONG"]
}
"#
        .replace("LONG", &long),
    );
    let (ended, took) = interrupted(&script, &[400]);
    assert_eq!(ended.status.code(), Some(130), "{}", err(&ended));
    let mut left: Vec<String> = out(&ended).lines().map(str::to_owned).collect();
    left.sort();
    assert_eq!(left, ["left 1", "left 2"], "{}", err(&ended));
    assert!(took < Duration::from_secs(3), "{took:?}");
    assert_eq!(running(&format!("sleep {long}")), "");
}

#[test]
fn a_signal_ends_long_work_of_the_host_and_a_file_that_gives_nothing() {
    let scratch = Scratch::new("long");
    let fifo = scratch.0.join("pipe");
    let made = Command::new("mkfifo").arg(&fifo).status().unwrap();
    assert!(made.success());
    let fifo = fifo.to_str().unwrap();

    // The hash of a file that never ends: the reading is ended between two pieces.
    let long = own_time(44);
    let script = scratch.script(&format!(
        "defer {{ out.print \"tidied\" }}\n  \
         proc.start [\"sh\", \"-c\", \"exec yes y{long} > {fifo}\"]\n  \
         out.print file.sha256(\"{fifo}\")"
    ));
    let (ended, took) = interrupted(&script, &[400]);
    assert_eq!(ended.status.code(), Some(130), "{}", err(&ended));
    assert_eq!(
        (out(&ended), err(&ended)),
        ("tidied\n".into(), String::new())
    );
    assert!(took < Duration::from_secs(3), "{took:?}");
    assert_eq!(running(&format!("yes y{long}")), "");

    // The lines of a file that something still writes: the line that has come is
    // given, and the next is waited for as a program is.
    let long = own_time(45);
    let script = scratch.script(&format!(
        "defer {{ out.print \"tidied\" }}\n  \
         proc.start [\"sh\", \"-c\", \"exec 3> {fifo}; echo one >&3; exec sleep {long}\"]\n  \
         for line in file.lines(\"{fifo}\") {{ out.print line }}"
    ));
    let (ended, took) = interrupted(&script, &[500]);
    assert_eq!(ended.status.code(), Some(130), "{}", err(&ended));
    assert_eq!(
        (out(&ended), err(&ended)),
        ("one\ntidied\n".into(), String::new())
    );
    assert!(took < Duration::from_secs(3), "{took:?}");
    assert_eq!(running(&format!("sleep {long}")), "");
}

/// What a fact reads may have nothing to give for as long as it likes, as a pipe into which
/// nobody writes. A signal ends the run there at once, and its deferred steps are done.
#[test]
fn a_signal_ends_a_fact_that_waits_at_a_pipe() {
    let scratch = Scratch::new("waits");
    let long = own_time(46);
    let reads = [
        "out.print file.read(\"PIPE\")",
        "out.print file.read(\"PIPE.link\", \"replace\")",
        "out.print len(file.bytes(\"PIPE\"))",
        "out.print file.sha256(\"PIPE\")",
        "out.print file.hmac_sha256(\"PIPE\", utf8.encode(\"k\"))",
        "for line in file.lines(\"PIPE\") { let _l = line }",
        // In threads beside the run, each of which has a seat of its own.
        "_reads n each n in range(2) parallel 2\n}\n\naction _reads(n: int) {\n  let _n = n\n  out.print file.read(\"PIPE\")",
    ];
    std::thread::scope(|scope| {
        for (at, read) in reads.into_iter().enumerate() {
            // Something has the pipe open and writes one line; or nothing opens it at all.
            for written in [true, false] {
                let pipe = scratch.0.join(format!("pipe-{at}-{written}"));
                let made = Command::new("mkfifo").arg(&pipe).status().unwrap();
                assert!(made.success());
                let pipe = pipe.to_str().unwrap();
                std::os::unix::fs::symlink(pipe, format!("{pipe}.link")).unwrap();
                let begins = if written {
                    format!(
                        "proc.start [\"sh\", \"-c\", \"exec 3> {pipe}; echo one >&3; exec sleep {long}\"]\n  "
                    )
                } else {
                    String::new()
                };
                let script = scratch.file(
                    &format!("script-{at}-{written}.cotl"),
                    &format!(
                        "action main() {{\n  defer {{ out.print \"tidied\" }}\n  {begins}{}\n}}\n",
                        read.replace("PIPE", pipe)
                    ),
                );
                let checked = cotl().args(["check", &script]).ended();
                assert_eq!(checked.status.code(), Some(0), "{}", err(&checked));
                scope.spawn(move || {
                    let (ended, took) = interrupted(&script, &[600]);
                    let what = format!("{read}, written {written}: {}", err(&ended));
                    assert_eq!(ended.status.code(), Some(130), "{what}");
                    assert_eq!(out(&ended), "tidied\n", "{what}");
                    assert_eq!(err(&ended), "", "{what}");
                    assert!(took < Duration::from_secs(2), "{what} {took:?}");
                });
            }
        }
    });
}

/// A run that has nothing more to do at a signal ends in the same way, and not as one that
/// failed: no step counts after the one that was given up.
#[test]
fn a_signal_at_a_pipe_ends_a_run_that_puts_nothing_off() {
    let scratch = Scratch::new("plain");
    let pipe = scratch.0.join("pipe");
    let made = Command::new("mkfifo").arg(&pipe).status().unwrap();
    assert!(made.success());
    let pipe = pipe.to_str().unwrap();
    for read in [
        "for line in file.lines(\"PIPE\") { out.print line }",
        "out.print file.read(\"PIPE\")",
    ] {
        let script = scratch.script(&read.replace("PIPE", pipe));
        let (ended, _) = interrupted(&script, &[400]);
        assert_eq!(ended.status.code(), Some(130), "{read}: {}", err(&ended));
        assert_eq!((out(&ended), err(&ended)), (String::new(), String::new()));
    }
}

/// Each of several readings of one pipe is told of the line that comes, and one of them takes
/// it. The others wait on, and a signal ends them too.
#[test]
fn a_signal_ends_the_facts_that_wait_at_one_pipe() {
    let scratch = Scratch::new("shared");
    let long = own_time(47);
    let reads = [
        "out.print file.read(\"PIPE\")",
        "out.print file.sha256(\"PIPE\")",
        "for line in file.lines(\"PIPE\") { let _l = line }",
    ];
    for (at, read) in reads.into_iter().enumerate() {
        let pipe = scratch.0.join(format!("pipe-{at}"));
        let made = Command::new("mkfifo").arg(&pipe).status().unwrap();
        assert!(made.success());
        let pipe = pipe.to_str().unwrap();
        let text = format!(
            r#"action main() {{
  defer {{ out.print "tidied" }}
  proc.start ["sh", "-c", "exec 3> $0; sleep 0.4; echo one >&3; exec sleep {long}", "{pipe}"]
  _reads n each n in range(8) parallel 8
}}

action _reads(n: int) {{
  let _n = n
  {}
}}
"#,
            read.replace("PIPE", pipe)
        );
        let script = scratch.file(&format!("script-{at}.cotl"), &text);
        let (ended, took) = interrupted(&script, &[1200]);
        let what = format!("{read}: {}", err(&ended));
        assert_eq!(ended.status.code(), Some(130), "{what}");
        assert_eq!(out(&ended), "tidied\n", "{what}");
        assert!(took < Duration::from_secs(3), "{what} {took:?}");
    }
    assert_eq!(running(&format!("sleep {long}")), "");
}

/// The one line that comes to a pipe is given to one of those that read it, and the others read
/// to its end: that a line was there, and is gone, is no failure of theirs.
#[test]
fn what_comes_to_a_pipe_is_given_to_one_of_those_that_read_it() {
    let scratch = Scratch::new("taken");
    let reads = [
        "out.print trim(file.read(\"PIPE\"))",
        "out.print trim(utf8.decode(file.bytes(\"PIPE\")))",
        "for line in file.lines(\"PIPE\") { out.print line }",
    ];
    for (at, read) in reads.into_iter().enumerate() {
        let pipe = scratch.0.join(format!("pipe-{at}"));
        let made = Command::new("mkfifo").arg(&pipe).status().unwrap();
        assert!(made.success());
        let pipe = pipe.to_str().unwrap();
        let text = format!(
            r#"action main() {{
  proc.start ["sh", "-c", "exec 3> $0; sleep 0.4; echo one >&3; sleep 0.3", "{pipe}"]
  _reads n each n in range(8) parallel 8
}}

action _reads(n: int) {{
  let _n = n
  {}
}}
"#,
            read.replace("PIPE", pipe)
        );
        let script = scratch.file(&format!("script-{at}.cotl"), &text);
        let ended = cotl().args(["run", &script]).ended();
        assert_eq!(ended.status.code(), Some(0), "{read}: {}", err(&ended));
        assert_eq!(out(&ended).trim(), "one", "{read}: {}", err(&ended));
    }
}

/// Lines are read to the end of a pipe with a name, whether the script names it or has it as its
/// standard input.
#[test]
fn the_lines_of_a_pipe_with_a_name_end_where_it_is_closed() {
    let scratch = Scratch::new("closed");
    let pipe = scratch.0.join("pipe");
    let made = Command::new("mkfifo").arg(&pipe).status().unwrap();
    assert!(made.success());
    let writer = || {
        let mut writer = Command::new("sh");
        writer.args([
            "-c",
            "exec 3> \"$0\"; echo one >&3; sleep 0.4; echo two >&3",
        ]);
        writer.arg(&pipe).started()
    };
    let of = |lines: &str| format!("for line in {lines} {{ out.print line }}\n  out.print \"end\"");

    let script = scratch.script(&of(&format!("file.lines(\"{}\")", pipe.display())));
    let mut writes = writer();
    let ended = cotl().args(["run", &script]).ended();
    assert_eq!(out(&ended), "one\ntwo\nend\n", "{}", err(&ended));
    assert!(writes.status().success());

    let script = scratch.script(&of("script.lines"));
    let mut writes = writer();
    let input = std::fs::File::open(&pipe).unwrap();
    let ended = cotl().args(["run", &script]).ended_reading(input);
    assert_eq!(out(&ended), "one\ntwo\nend\n", "{}", err(&ended));
    assert!(writes.status().success());
}

/// A standard input whose reads do not wait may be read by others too. One that finds nothing
/// there, as another has taken the line, waits on: that is not the end of the input.
#[test]
fn an_input_that_others_read_too_ends_where_it_is_closed() {
    use std::os::unix::fs::OpenOptionsExt;
    let scratch = Scratch::new("others");
    let closed = scratch.0.join("closed");
    for (at, read) in [
        "for line in script.lines { out.print line }",
        "out.print trim(script.input)",
    ]
    .into_iter()
    .enumerate()
    {
        let pipe = scratch.0.join(format!("pipe-{at}"));
        let made = Command::new("mkfifo").arg(&pipe).status().unwrap();
        assert!(made.success());
        let mut reads = std::fs::File::options();
        let reads = reads.read(true).custom_flags(libc::O_NONBLOCK).open(&pipe);
        let reads = reads.unwrap();
        let mut writes = std::fs::File::options().write(true).open(&pipe).unwrap();
        let script = scratch.script(&format!(
            "{read}\n  out.print f\"closed {{file.exists(\"{}\")}}\"",
            closed.display()
        ));
        let tools: Vec<_> = std::iter::repeat_with(|| {
            let mut tool = cotl();
            tool.args(["run", &script])
                .stdin(reads.try_clone().unwrap())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .started()
        })
        .take(8)
        .collect();
        for number in 0..20 {
            std::thread::sleep(Duration::from_millis(40));
            writes
                .write_all(format!("line {number}\n").as_bytes())
                .unwrap();
        }
        std::fs::write(&closed, "").unwrap();
        drop(writes);
        let mut given = 0;
        for tool in tools {
            let ended = tool.ended();
            assert_eq!(ended.status.code(), Some(0), "{read}: {}", err(&ended));
            assert!(out(&ended).ends_with("closed true\n"), "{read}: {ended:?}");
            given += out(&ended).matches("line ").count();
        }
        assert_eq!(given, 20, "{read}");
        std::fs::remove_file(&closed).unwrap();
    }
}

/// A pipe that the script was given by its number is open in the program that gave it too, and
/// the reads of that program wait as they did.
#[test]
fn a_pipe_that_is_read_by_its_number_is_as_it_was_for_others() {
    use std::os::fd::AsRawFd;
    let scratch = Scratch::new("number");
    let script = scratch.script("out.print file.read(\"/dev/fd/0\")");
    let (reads, mut writes) = std::io::pipe().unwrap();
    writes.write_all(b"given").unwrap();
    drop(writes);
    let ended = cotl()
        .args(["run", &script])
        .ended_reading(reads.try_clone().unwrap());
    assert_eq!(out(&ended), "given\n", "{}", err(&ended));
    // SAFETY: the file is open for as long as `reads` is there, and its flags are a number.
    let flags = unsafe { libc::fcntl(reads.as_raw_fd(), libc::F_GETFL) };
    assert!(flags != -1 && flags & libc::O_NONBLOCK == 0, "{flags}");
}

/// A reading that waits gives all that comes, also where it comes in pieces, and another
/// program ends meanwhile, which wakes the host.
#[test]
fn a_fact_that_waits_at_a_pipe_gives_all_that_is_written() {
    let scratch = Scratch::new("pieces");
    let folder = scratch.0.to_str().unwrap();
    for name in ["text", "bytes", "hash"] {
        let made = Command::new("mkfifo").arg(scratch.0.join(name)).status();
        assert!(made.unwrap().success());
    }
    let script = scratch.script(&format!(
        r#"for name in ["text", "bytes", "hash"] {{
    let pipe = f"{folder}/{{name}}"
    proc.start ["sh", "-c", "sleep 0.1; exec 3> $0; printf one >&3; sleep 0.2; printf two >&3; sleep 0.1; printf three >&3", pipe]
    proc.start ["sleep", "0.05"]
    proc.start ["sleep", "0.15"]
    if name == "text" {{ out.print file.read(pipe) }}
    if name == "bytes" {{ out.print utf8.decode(file.bytes(pipe, count=5)) }}
    if name == "hash" {{ out.print file.sha256(pipe) == hex.encode(hash.sha256(utf8.encode("onetwothree"))) }}
  }}"#
    ));
    let ended = cotl().args(["run", &script]).ended();
    assert_eq!(
        (out(&ended), err(&ended)),
        ("onetwothree\nonetw\ntrue\n".into(), String::new())
    );
}

/// A signal that ended the run does not end a reading of its deferred steps, and one more does.
#[test]
fn a_deferred_step_waits_at_a_pipe_until_one_more_signal() {
    let scratch = Scratch::new("deferred");
    let pipe = scratch.0.join("pipe");
    let made = Command::new("mkfifo").arg(&pipe).status().unwrap();
    assert!(made.success());
    let pipe = pipe.to_str().unwrap();
    let writes_after = |seconds: &str| {
        scratch.script(&format!(
            "proc.start [\"sh\", \"-c\", \"trap '' INT; sleep {seconds}; echo late > {pipe}\"]\n  \
             defer {{ out.print file.read(\"{pipe}\") }}\n  \
             while true {{ let x = 1 }}"
        ))
    };
    // Where the system does not say that a program takes signals, they come a second later.
    let (ended, _) = interrupted(&writes_after("2.2"), &[300]);
    assert_eq!(ended.status.code(), Some(130), "{}", err(&ended));
    assert_eq!(out(&ended), "late\n\n", "{}", err(&ended));
    let (ended, took) = interrupted(&writes_after("20"), &[300, 600]);
    assert_eq!(ended.status.code(), Some(130), "{}", err(&ended));
    assert_eq!(out(&ended), "", "{}", err(&ended));
    assert!(took < Duration::from_secs(10), "{took:?}");
}

#[test]
fn a_host_that_is_stuck_ends_at_a_second_signal_after_a_while() {
    let scratch = Scratch::new("stuck");
    let fifo = scratch.0.join("pipe");
    let made = Command::new("mkfifo").arg(&fifo).status().unwrap();
    assert!(made.success());
    // Nothing ever reads from the pipe, so the system does not return from opening
    // it, and no signal is taken. One more signal after two seconds ends the host
    // where it stands, as one that is killed ends: no deferred step is done.
    let script = scratch.script(&format!(
        "defer {{ out.print \"tidied\" }}\n  file.write \"{}\" text=\"a\" append=true",
        fifo.display()
    ));
    let (ended, took) = interrupted(&script, &[300, 600, 2500]);
    assert_eq!(ended.status.code(), Some(130), "{}", err(&ended));
    assert_eq!((out(&ended), err(&ended)), (String::new(), String::new()));
    assert!(took >= Duration::from_millis(2300), "{took:?}");
    assert!(took < Duration::from_secs(5), "{took:?}");
}

/// Starts the tool on a script, and sends it TERM a little after this file is
/// there, so that the step after the one that wrote the file goes on by then; and
/// once more at each of the times that follow, counted from the first signal. What
/// is given back is how it ended, and how long that took from the first signal.
fn ended_once_there(script: &str, there: &std::path::Path, again: &[u64]) -> (Output, Duration) {
    let mut tool = cotl()
        .args(["run", script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .started();
    let began = Instant::now();
    while !there.exists() {
        if began.elapsed() > Duration::from_secs(30) {
            let _ = tool.kill();
            panic!("the run did not come to write {there:?}");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    std::thread::sleep(Duration::from_millis(100));
    let tool_is = tool.id().to_string();
    let term = || {
        let sent = Command::new("kill")
            .args(["-TERM", &tool_is])
            .status()
            .unwrap();
        assert!(sent.success());
    };
    term();
    let first = Instant::now();
    for millis in again {
        std::thread::sleep(Duration::from_millis(*millis).saturating_sub(first.elapsed()));
        term();
    }
    let ended = tool.ended();
    (ended, first.elapsed())
}

#[test]
fn a_signal_in_the_middle_of_deferred_steps_lets_that_defer_end() {
    let scratch = Scratch::new("in-defer");
    let at = |name: &str| scratch.0.join(name);

    // The program that a deferred step waits for is not sent the signal that a
    // process sent to the tool: it ends by itself, the steps after it are done, and
    // then the other deferred steps. The run was ended all the same.
    let script = scratch.script(&format!(
        "defer {{ out.print \"outer\" }}\n  \
         defer {{\n    \
         proc.run [\"sh\", \"-c\", \"echo began > {}; sleep 1; echo cleaned\"]\n    \
         out.print \"after\"\n  }}\n  \
         out.print \"body\"",
        at("began-1").display()
    ));
    let (ended, took) = ended_once_there(&script, &at("began-1"), &[]);
    assert_eq!(ended.status.code(), Some(143), "{}", err(&ended));
    assert_eq!(
        (out(&ended), err(&ended)),
        ("body\ncleaned\nafter\nouter\n".into(), String::new())
    );
    assert!(took < Duration::from_secs(5), "{took:?}");
    assert!(RFC_0018.contains(
        "| `defer { proc.run [\"sh\", \"-c\", \"sleep 1; echo cleaned\"] }`, then `out.print \"body\"`, and TERM to the host alone while that `sleep` runs | 143, with the lines `body` and `cleaned` |"
    ));

    // A deferred step that waits for the end of a started program goes on waiting.
    let script = scratch.script(&format!(
        "proc.start [\"sh\", \"-c\", \"sleep 1.2; echo ended > {}\"] as helper\n  \
         defer {{ out.print \"outer\" }}\n  \
         defer {{\n    \
         file.write \"{}\" text=\"x\"\n    \
         proc.wait helper\n    \
         out.print \"after\"\n  }}\n  \
         out.print \"body\"",
        at("ended-2").display(),
        at("began-2").display()
    ));
    let (ended, took) = ended_once_there(&script, &at("began-2"), &[]);
    assert_eq!(ended.status.code(), Some(143), "{}", err(&ended));
    assert_eq!(
        (out(&ended), err(&ended)),
        ("body\nafter\nouter\n".into(), String::new())
    );
    assert_eq!(std::fs::read_to_string(at("ended-2")).unwrap(), "ended\n");
    assert!(took < Duration::from_secs(5), "{took:?}");

    // Deferred steps that are each answered at once take the signal between two of
    // them, and go on to the end of their `defer`.
    let script = scratch.script(&format!(
        "defer {{ out.print \"outer\" }}\n  \
         defer {{\n    \
         file.write \"{}\" text=\"x\"\n    \
         let until = clock.now + 800ms\n    \
         while clock.now < until {{ out.print \"\" end=\"\" }}\n    \
         out.print \"counted\"\n  }}\n  \
         out.print \"body\"",
        at("began-3").display()
    ));
    let (ended, took) = ended_once_there(&script, &at("began-3"), &[]);
    assert_eq!(ended.status.code(), Some(143), "{}", err(&ended));
    assert_eq!(
        (out(&ended), err(&ended)),
        ("body\ncounted\nouter\n".into(), String::new())
    );
    assert!(took < Duration::from_secs(5), "{took:?}");

    // A second signal ends the deferred steps as well, and the program of such a
    // step is sent it: nothing more is done.
    let long = own_time(71);
    let script = scratch.script(&format!(
        "defer {{ out.print \"outer\" }}\n  \
         defer {{\n    \
         proc.run [\"sh\", \"-c\", \"echo began > {}; exec sleep {long}\"]\n    \
         out.print \"after\"\n  }}\n  \
         out.print \"body\"",
        at("began-4").display()
    ));
    let (ended, took) = ended_once_there(&script, &at("began-4"), &[300]);
    assert_eq!(ended.status.code(), Some(143), "{}", err(&ended));
    assert_eq!((out(&ended), err(&ended)), ("body\n".into(), String::new()));
    assert!(took < Duration::from_secs(3), "{took:?}");
    assert_eq!(running(&format!("sleep {long}")), "");

    // The deferred steps have their time, and no longer: a program of such a step
    // that still runs then is ended, and the run is let go.
    let long = own_time(72);
    let script = scratch.script(&format!(
        "defer {{ out.print \"outer\" }}\n  \
         defer {{\n    \
         proc.run [\"sh\", \"-c\", \"echo began > {}; exec sleep {long}\"]\n    \
         out.print \"after\"\n  }}\n  \
         out.print \"body\"",
        at("began-5").display()
    ));
    let (ended, took) = ended_once_there(&script, &at("began-5"), &[]);
    assert_eq!(ended.status.code(), Some(143), "{}", err(&ended));
    assert_eq!((out(&ended), err(&ended)), ("body\n".into(), String::new()));
    assert!(took >= Duration::from_secs(14), "{took:?}");
    assert!(took < Duration::from_secs(19), "{took:?}");
    assert_eq!(running(&format!("sleep {long}")), "");
}

/// Starts the tool on a script with `head -n 1` at its output, and writes the file
/// `gone` once `head` has ended: from then on nobody reads what the script prints.
/// What is given back is the line that `head` read, and how the tool ended.
fn read_once(script: &str, gone: &std::path::Path) -> (String, Output) {
    let mut tool = cotl()
        .args(["run", script])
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
    std::fs::write(gone, "").unwrap();
    let ended = tool.ended();
    (String::from_utf8_lossy(&first.stdout).into_owned(), ended)
}

/// The steps of a script that wait until this file is there.
const UNTIL_THERE: &str =
    r#"proc.run ["sh", "-c", "while [ ! -e \"$1\" ]; do sleep 0.02; done", "sh", "GONE"]"#;

/// Once what read the output has gone, what a deferred step prints is let go, and
/// the step is done: the rest of its `defer` is done, and the run ends as PIPE
/// would end it.
#[test]
fn what_a_deferred_step_prints_to_nobody_is_let_go() {
    let scratch = Scratch::new("pipe-defer");
    let at = |name: &str| scratch.0.join(name);
    let path = |name: &str| at(name).display().to_string();

    // A step of the run wrote to nobody, and the deferred steps print after it.
    let script = scratch.file(
        "script.cotl",
        &r#"action main() {
  defer { file.write "MARK" text="outer" append=true }
  defer {
    out.print "cleaning"
    file.write "MARK" text="inner " append=true
  }
  for n in range(50000) { out.print n }
}
"#
        .replace("MARK", &path("mark-1")),
    );
    let (first, ended) = read_once(&script, &at("gone-1"));
    assert_eq!(first, "0\n");
    assert_eq!(ended.status.code(), Some(141), "{}", err(&ended));
    assert_eq!(err(&ended), "");
    assert_eq!(
        std::fs::read_to_string(at("mark-1")).unwrap(),
        "inner outer"
    );

    // A deferred step is the first that writes to nobody: the run ends as PIPE
    // would end it from there, and does that `defer` to its end.
    let script = scratch.file(
        "script.cotl",
        &r#"action main() {
  defer {
    out.print "bye"
    file.write "MARK" text="tidied"
  }
  out.print "first"
  UNTIL_THERE
}
"#
        .replace("UNTIL_THERE", UNTIL_THERE)
        .replace("MARK", &path("mark-2"))
        .replace("GONE", &path("gone-2")),
    );
    let (first, ended) = read_once(&script, &at("gone-2"));
    assert_eq!(first, "first\n");
    assert_eq!(ended.status.code(), Some(141), "{}", err(&ended));
    assert_eq!(err(&ended), "");
    assert_eq!(std::fs::read_to_string(at("mark-2")).unwrap(), "tidied");

    // Of uses side by side, one writes to nobody while another is in the middle of
    // deferred steps: the program that its deferred step waits for is not sent
    // PIPE, and that `defer` is done to its end.
    let script = scratch.file(
        "script.cotl",
        &r#"action main() {
  out.print "first"
  _work n each n in [1, 2] concurrent 2
}

action _work(n: int) {
  if n == 1 {
    defer { proc.run ["sh", "-c", "sleep 1.5; echo tidied > \"$1\"", "sh", "MARK"] }
  } else {
    UNTIL_THERE
    out.print "to nobody"
  }
}
"#
        .replace("UNTIL_THERE", UNTIL_THERE)
        .replace("MARK", &path("mark-3"))
        .replace("GONE", &path("gone-3")),
    );
    let (first, ended) = read_once(&script, &at("gone-3"));
    assert_eq!(first, "first\n");
    assert_eq!(ended.status.code(), Some(141), "{}", err(&ended));
    assert_eq!(err(&ended), "");
    assert_eq!(std::fs::read_to_string(at("mark-3")).unwrap(), "tidied\n");
}

/// A run with uses side by side, of which one computes when the signal comes and
/// finds its word, gives up what the others had asked: also the program that a
/// deferred step of another use waits for, which is sent the signal with the rest
/// and holds the end up for no while.
#[test]
fn a_run_that_finds_the_word_ends_the_program_of_a_deferred_step_at_once() {
    let scratch = Scratch::new("word-defer");
    let long = own_time(73);
    let spins = scratch.0.join("spins");
    let script = scratch.file(
        "script.cotl",
        &r#"action main() {
  _work n each n in [1, 2] concurrent 2
}

action _work(n: int) {
  if n == 1 {
    defer { proc.run ["sleep", "LONG"] }
  } else {
    file.write "SPINS" text=""
    while true { }
  }
}
"#
        .replace("SPINS", &spins.display().to_string())
        .replace("LONG", &long),
    );
    let (ended, took) = ended_once_there(&script, &spins, &[]);
    assert_eq!(ended.status.code(), Some(143), "{}", err(&ended));
    assert_eq!(err(&ended), "");
    assert!(took < Duration::from_secs(3), "{took:?}");
    assert_eq!(running(&format!("sleep {long}")), "");
}

/// A signal that reaches the program of a deferred step itself, as the signal of
/// ctrl+c at a terminal does and that of a service manager which signals each
/// process of its unit, ends that program: its step has failed, which ends its
/// `defer` unless an `else` takes the failure.
#[test]
fn a_signal_to_the_whole_group_ends_the_program_of_a_deferred_step() {
    use std::os::unix::process::CommandExt;

    let scratch = Scratch::new("group-defer");
    let long = own_time(74);
    let steps = [
        (
            r#"proc.run ["sh", "-c", "echo began > \"$1\"; exec sleep LONG", "sh", "BEGAN"]"#,
            "body\nouter\n",
        ),
        (
            r#"proc.run ["sh", "-c", "echo began > \"$1\"; exec sleep LONG", "sh", "BEGAN"] else { out.print f"{failed.code}" }"#,
            "body\nsignal\nafter\nouter\n",
        ),
    ];
    for (number, (step, said)) in steps.into_iter().enumerate() {
        let began = scratch.0.join(format!("began-{number}"));
        let script = scratch.file(
            "script.cotl",
            &r#"action main() {
  defer { out.print "outer" }
  defer {
    STEP
    out.print "after"
  }
  out.print "body"
}
"#
            .replace("STEP", step)
            .replace("LONG", &long)
            .replace("BEGAN", &began.display().to_string()),
        );
        let tool = cotl()
            .args(["run", &script])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .started();
        let from = Instant::now();
        while !began.exists() {
            assert!(from.elapsed() < Duration::from_secs(30), "{number}");
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(100));
        // The tool leads its group: the signal goes to it and to the program.
        let sent = Command::new("kill")
            .args(["-TERM", "--", &format!("-{}", tool.id())])
            .status()
            .unwrap();
        assert!(sent.success());
        let sent = Instant::now();
        let ended = tool.ended();
        assert_eq!(ended.status.code(), Some(143), "{number}: {}", err(&ended));
        assert_eq!(out(&ended), said, "{number}: {}", err(&ended));
        assert!(sent.elapsed() < Duration::from_secs(3), "{number}");
        assert_eq!(running(&format!("sleep {long}")), "", "{number}");
    }
}

#[test]
fn a_program_that_a_step_waits_for_has_a_while_to_end_at_a_signal() {
    let scratch = Scratch::new("grace");
    let marker = scratch.0.join("cleaned");
    // The program is sent the signal that the host was sent, and ends by it in its
    // own way: what it does at the signal is done.
    let long = own_time(51);
    let script = scratch.script(&format!(
        "defer {{ out.print \"tidied\" }}\n  \
         proc.run [\"sh\", \"-c\", \"sleep {long} & trap 'kill $!; echo yes > {}; exit 0' INT; wait\"]",
        marker.display()
    ));
    let (ended, took) = interrupted(&script, &[400]);
    assert_eq!(ended.status.code(), Some(130), "{}", err(&ended));
    assert_eq!(
        (out(&ended), err(&ended)),
        ("tidied\n".into(), String::new())
    );
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "yes\n");
    assert!(took < Duration::from_secs(3), "{took:?}");
    assert_eq!(running(&format!("sleep {long}")), "");

    // One that does not end at the signal is sent KILL after five seconds, and at
    // once where a second signal comes, which ends the deferred steps as well.
    let long = own_time(52);
    let script = scratch.script(
        &"defer { out.print \"tidied\" }\n  \
          proc.run [\"sh\", \"-c\", \"trap '' INT; exec sleep LONG\"]"
            .replace("LONG", &long),
    );
    let (ended, took) = interrupted(&script, &[400]);
    assert_eq!(ended.status.code(), Some(130), "{}", err(&ended));
    assert_eq!(
        (out(&ended), err(&ended)),
        ("tidied\n".into(), String::new())
    );
    assert!(took >= Duration::from_millis(5300), "{took:?}");
    assert!(took < Duration::from_secs(9), "{took:?}");
    assert_eq!(running(&format!("sleep {long}")), "");

    let (ended, took) = interrupted(&script, &[400, 900]);
    assert_eq!(ended.status.code(), Some(130), "{}", err(&ended));
    assert_eq!((out(&ended), err(&ended)), (String::new(), String::new()));
    assert!(took < Duration::from_secs(3), "{took:?}");
    assert_eq!(running(&format!("sleep {long}")), "");
}

#[test]
fn a_pattern_that_ends_with_two_stars_gives_every_name_below() {
    let scratch = Scratch::new("stars");
    let folder = scratch.0.to_str().unwrap();
    for file in [
        "tree/a/b/one.txt",
        "tree/a/.hidden",
        "tree/.git/x",
        "tree/top.txt",
    ] {
        let path = scratch.0.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "x").unwrap();
    }
    let script = scratch.script(&format!(
        "for pattern in [\"tree/**\", \"tree/**/*\", \"tree/**/**\", \"tree/a/**\", \"tree/**/b/**\"] {{\n    \
         let found = [path.relative(p, \"{folder}\") for p in file.glob(path.join(\"{folder}\", pattern))]\n    \
         out.print join(found, \" \")\n  }}"
    ));
    let ended = run(&script, &[]);
    let all = "tree/a tree/a/b tree/a/b/one.txt tree/top.txt";
    assert_eq!(
        out(&ended),
        format!("{all}\n{all}\n{all}\ntree/a/b tree/a/b/one.txt\ntree/a/b/one.txt\n"),
        "{}",
        err(&ended)
    );
    assert_eq!(ended.status.code(), Some(0));

    // With more than one `**` a folder is reached at more than one part of the
    // pattern, and a path is still found once, which a build that checks itself
    // holds the host to. `..` is a name that is looked for, in every folder.
    let deep = "a/".repeat(20);
    let path = scratch.0.join("deep").join(&deep).join("leaf");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, "x").unwrap();
    let script = scratch.script(&format!(
        "for pattern in [\"deep/**/a/**/a/**/leaf\", \"deep/**/a/**/a/**\", \"deep/**/../**/leaf\"] {{\n    \
         out.print len(file.glob(path.join(\"{folder}\", pattern)))\n  }}"
    ));
    let ended = run(&script, &[]);
    assert_eq!(out(&ended), "1\n19\n21\n", "{}", err(&ended));

    // A part that is a name is looked for and not read: it is found in a folder that
    // may be gone into and not read, also after `**`.
    use std::os::unix::fs::PermissionsExt;
    let closed = scratch.0.join("closed");
    std::fs::create_dir_all(closed.join("in")).unwrap();
    std::fs::write(closed.join("in/known.txt"), "x").unwrap();
    let mode =
        |mode| std::fs::set_permissions(closed.join("in"), std::fs::Permissions::from_mode(mode));
    mode(0o300).unwrap();
    let script = scratch.script(&format!(
        "for pattern in [\"closed/in/known.txt\", \"closed/**/known.txt\", \"closed/in/*\", \"closed/*/../in/known.txt\"] {{\n    \
         out.print len(file.glob(path.join(\"{folder}\", pattern)))\n  }}"
    ));
    let ended = run(&script, &[]);
    mode(0o700).unwrap();
    assert_eq!(out(&ended), "1\n1\n0\n1\n", "{}", err(&ended));
}

/// `--trace` prints each call on the standard error before it is done, with its file
/// and line, as a file writes the call: the argument that may stand first without its
/// name, the others as `NAME=VALUE`, and each value as a file writes it, on one line
/// and with no character that a terminal acts on.
#[test]
fn each_call_is_printed_before_it_is_done_with_trace() {
    let scratch = Scratch::new("trace");
    let folder = scratch.0.to_str().unwrap();
    let script = scratch.script(&format!(
        "out.print \"hello\"\n  \
         proc.read [\"sh\", \"-c\", \"echo one; echo two\"] as got\n  \
         proc.run [\"true\"] ok=[0, 1] within=5s\n  \
         file.write \"{folder}/out.txt\" text=got append=true\n  \
         proc.run [\"sh\", \"-c\", \"exit 3\"] env={{TOKEN: \"a b\", HOME: none}} input=\"line\\n\\u{{1b}}[31m\""
    ));
    let ended = cotl().args(["run", "--trace", &script]).ended();
    assert_eq!(ended.status.code(), Some(3));
    assert_eq!(out(&ended), "hello\n");
    assert_eq!(
        err(&ended),
        format!(
            "{script}:2: out.print \"hello\"\n\
             {script}:3: proc.read [\"sh\", \"-c\", \"echo one; echo two\"]\n\
             {script}:4: proc.run [\"true\"] ok=[0, 1] within=5s\n\
             {script}:5: file.write \"{folder}/out.txt\" text=\"one\\ntwo\" append=true\n\
             {script}:6: proc.run [\"sh\", \"-c\", \"exit 3\"] env={{TOKEN: \"a b\", HOME: none}} input=\"line\\n\\u{{1b}}[31m\"\n\
             {script}:6: exit: sh ended with status 3\n"
        )
    );
    assert_eq!(
        std::fs::read_to_string(scratch.0.join("out.txt")).unwrap(),
        "one\ntwo"
    );

    // Without it nothing is printed but the failure.
    let ended = run(&script, &[]);
    assert_eq!(
        err(&ended),
        format!("{script}:6: exit: sh ended with status 3\n")
    );
}

/// The examples of a file are computed when it is checked and before it is run, with
/// what they are given and with nothing of the machine: a fact that is not given is
/// the empty value of its type. One that does not hold is an error of the file, and
/// nothing of the file is done.
#[test]
fn the_examples_of_a_file_are_computed_before_it_runs() {
    let scratch = Scratch::new("examples");
    let marker = scratch.0.join("made");
    let functions = "fn double(n) = n * 2\n\
        fn root() = if file.exists(\"/\") then \"here\" else \"elsewhere\"\n\
        fn home() = env(\"HOME\") ?? \"none\"\n";
    let holds = "example double(2) gives 4\n\
        example root() gives \"elsewhere\"\n\
        example root() given {file: {exists: true}} gives \"here\"\n\
        example root() given {\"file.exists\": true} gives \"here\"\n\
        example home() gives \"none\"\n\
        example home() given {env: \"/root\"} gives \"/root\"\n\
        example [1, 2] + [3] gives [1, 2, 3]\n";
    let main = format!(
        "action main() {{\n  file.write \"{}\" text=root()\n  out.print home()\n}}\n",
        marker.display()
    );

    // Every example holds: the file is run, and reads the machine as it is.
    let good = scratch.file("good.cotl", &format!("{functions}{holds}{main}"));
    let checked = cotl().args(["check", &good]).ended();
    assert_eq!(checked.status.code(), Some(0), "{}", out(&checked));
    let ended = cotl()
        .args(["run", &good])
        .env("HOME", "/somewhere")
        .ended();
    assert_eq!(
        (ended.status.code(), out(&ended)),
        (Some(0), "/somewhere\n".into())
    );
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "here");
    std::fs::remove_file(&marker).unwrap();

    // Two do not hold: each is a finding that names both values, or the failure, and
    // the file is not run.
    let bad = scratch.file(
        "bad.cotl",
        &format!(
            "{functions}example double(2) gives 5\n{holds}example double(\"a\") gives 1\n{main}"
        ),
    );
    let first = format!("{bad}:4:1: error bad_example: the example gives 4, and not 5\n");
    let second = format!(
        "{bad}:12:1: error bad_example: the example fails with `wrong_kind`: `*` takes two \
         numbers, or a duration and a number: these are a text and an int, and was to give 1\n"
    );
    let checked = cotl().args(["check", &bad]).ended();
    assert_eq!(checked.status.code(), Some(1));
    assert_eq!(
        out(&checked),
        format!("{first}{second}1 file: 2 errors, 0 warnings\n")
    );
    let ended = run(&bad, &[]);
    assert_eq!(ended.status.code(), Some(2));
    assert_eq!(
        (out(&ended), err(&ended)),
        (String::new(), format!("{first}{second}"))
    );
    assert!(!marker.exists());
}

/// An example directly after an action is worked out with what its record gives: the
/// arguments, the facts, and what each action gives, under their names. No action is
/// used. A list says which actions are used, in order, and any other value what the
/// run gives, where a record need hold only the fields that are written.
#[test]
fn the_examples_of_an_action_are_worked_out() {
    let scratch = Scratch::new("action-examples");
    let marker = scratch.0.join("made");
    let actions = format!(
        "action main(server: text, dry: bool = false) {{\n  \
         proc.read [\"git\", \"describe\"] as version\n  \
         if version == none {{ script.fail \"no version\" status=2 }}\n  \
         if not dry {{ proc.run [\"touch\", \"{}\"] }}\n  \
         out.print f\"deployed {{version}}\"\n  \
         return {{version: version, to: server}}\n}}\n",
        marker.display()
    );
    let count = "action _count(path: text) {\n  let n = 0\n  \
                 for line in file.lines(path) { set n += 1 }\n  return n\n}\n";
    let holds = "example {server: \"web1\", proc: {read: \"v1.2\"}} gives [\"proc.read\", \"proc.run\", \"out.print\"]\n\
        example {server: \"web1\", dry: true, proc: {read: \"v1.2\"}} gives [\"proc.read\", \"out.print\"]\n\
        example {server: \"web1\"} gives [\"proc.read\", \"script.fail\"]\n\
        example {server: \"web1\", \"proc.read\": \"v1.2\"} gives {version: \"v1.2\"}\n";
    let counts = "example {path: \"x\", file: {lines: [\"a\", \"b\", \"c\"]}} gives 3\n\
        example {path: \"x\"} gives 0\n";
    let good = scratch.file("good.cotl", &format!("{actions}{holds}{count}{counts}"));
    let checked = cotl().args(["check", &good]).ended();
    assert_eq!(checked.status.code(), Some(0), "{}", out(&checked));

    let bad = scratch.file(
        "bad.cotl",
        &format!(
            "{actions}{holds}\
             example {{server: \"web1\", \"proc.read\": \"v1.2\"}} gives {{version: \"v9\"}}\n\
             example {{server: \"web1\", proc: {{read: \"v1.2\"}}}} gives [\"proc.read\"]\n\
             example {{server: \"web1\"}} gives {{version: \"v1\"}}\n"
        ),
    );
    let checked = cotl().args(["check", &bad]).ended();
    assert_eq!(checked.status.code(), Some(1));
    assert_eq!(
        out(&checked),
        format!(
            "{bad}:12:1: error bad_example: the example of `main` gives {{version: \"v1.2\", to: \"web1\"}}, and not {{version: \"v9\"}}\n\
             {bad}:13:1: error bad_example: the example of `main` uses [\"proc.read\", \"proc.run\", \"out.print\"], and not [\"proc.read\"]\n\
             {bad}:14:1: error bad_example: the example of `main` fails at line 3 with `failed`: no version, and was to give {{version: \"v1\"}}\n\
             1 file: 3 errors, 0 warnings\n"
        )
    );
    // No example started the program of its action.
    assert!(!marker.exists());
}

/// `cotl try FILE:LINE` works out the action that stands on that line, with what is
/// assumed for its arguments, for the facts and for what the actions give, and uses
/// nothing. It prints each call where a run would make it, and what the run would
/// give or its failure; its status is 0 where the run would end as done.
#[test]
fn an_action_is_tried_with_what_is_assumed() {
    let scratch = Scratch::new("try");
    let marker = scratch.0.join("made");
    let file = scratch.file(
        "deploy.cotl",
        &format!(
            "# Deploys the site to a server.\n\
             action main(server: text, dry: bool = false) {{\n  \
             defer {{ out.print \"tidied\" }}\n  \
             proc.read [\"git\", \"describe\"] as version\n  \
             if version == none {{ script.fail \"no version\" status=2 }}\n  \
             if not dry {{ proc.run [\"touch\", \"{}\"] within=5m }}\n  \
             return {{version: version, to: server}}\n}}\n\n\
             fn double(n) = n * 2\n",
            marker.display()
        ),
    );
    let tried = |options: &[&str]| cotl().arg("try").args(options).ended();
    let head = format!("{file}:2");
    let inside = format!("{file}:5");
    let touch = format!("proc.run [\"touch\", \"{}\"] within=5m", marker.display());

    // The line of the head, and any line of the action.
    let assumed = [
        "--assume",
        "server=\"web1\"",
        "--assume",
        "proc.read=\"v1.2\"",
    ];
    for line in [&head, &inside] {
        let ended = tried(&[&[line.as_str()][..], &assumed[..]].concat());
        assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
        assert_eq!(
            out(&ended),
            format!(
                "{file}:4: proc.read [\"git\", \"describe\"]\n\
                 {file}:6: {touch}\n\
                 {file}:3: out.print \"tidied\"\n\
                 gives {{version: \"v1.2\", to: \"web1\"}}\n\
                 used 20 units, 3 calls\n"
            )
        );
    }

    // As lines of JSON: a call that stands in a `defer` says so.
    let ended = tried(&[&["--json", head.as_str()][..], &assumed[..]].concat());
    let lines: Vec<String> = out(&ended).lines().map(str::to_owned).collect();
    assert_eq!(lines.len(), 5, "{}", out(&ended));
    assert_eq!(
        lines[0],
        format!(
            "{{\"kind\": \"call\", \"do\": \"proc.read\", \"with\": {{\"command\": [\"git\", \"describe\"]}}, \"file\": \"{file}\", \"line\": 4}}"
        )
    );
    assert!(
        lines[2].ends_with(", \"line\": 3, \"deferred\": true}"),
        "{}",
        lines[2]
    );
    assert_eq!(
        lines[3],
        "{\"kind\": \"gives\", \"value\": {\"version\": \"v1.2\", \"to\": \"web1\"}}"
    );
    assert_eq!(
        lines[4],
        "{\"kind\": \"summary\", \"action\": \"main\", \"calls\": 3, \"units\": 20}"
    );

    // A run that would fail: its failure is said after its calls, and the status is 1.
    let ended = tried(&[head.as_str(), "--assume", "server=\"web1\""]);
    assert_eq!(ended.status.code(), Some(1));
    assert!(
        out(&ended).contains(&format!(
            "{file}:5: script.fail \"no version\" status=2\n\
             {file}:3: out.print \"tidied\"\n\
             {file}:5: failed: no version\n"
        )),
        "{}",
        out(&ended)
    );
    let ended = tried(&[head.as_str()]);
    assert_eq!(ended.status.code(), Some(1));
    assert_eq!(
        out(&ended),
        "bad_arguments: `main` needs `server`\nused 0 units, 0 calls\n"
    );

    // The name of the action in the place of its line gives the same.
    let named = tried(&[&format!("{file}:main")]);
    assert_eq!(out(&named), out(&ended));
    assert_eq!(named.status.code(), Some(1));

    // Nothing was started, and a line with no action, or no line, is no use of it.
    assert!(!marker.exists());
    for (options, says) in [
        (
            vec![format!("{file}:10")],
            "cotl try: no rule and no action stands on line 10 of",
        ),
        (vec![file.clone()], "cotl try: takes FILE:LINE"),
        (vec![format!("{file}:mian")], "cotl try: no action of "),
        (
            vec![format!("{file}:lib.main")],
            "cotl try: takes FILE:LINE",
        ),
        (
            vec![head.clone(), "--assume".into(), "server".into()],
            "cotl try: --assume takes NAME=VALUE",
        ),
        (
            vec![head.clone(), "--assume".into(), "server=[".into()],
            "cotl try: --assume server: ",
        ),
    ] {
        let options: Vec<&str> = options.iter().map(String::as_str).collect();
        let ended = tried(&options);
        assert_eq!(ended.status.code(), Some(2), "{options:?}");
        assert!(
            err(&ended).starts_with(says),
            "{options:?}: {}",
            err(&ended)
        );
    }
}

/// A fact whose type names its values, as `script.os`, always has one of them: `??`
/// after it is never taken, and where an example or a try is not given it, it is the
/// first of them on every machine.
#[test]
fn a_fact_whose_type_names_its_values_is_the_first_of_them_where_it_is_not_given() {
    let scratch = Scratch::new("named-values");
    let file = scratch.file(
        "os.cotl",
        "let system = script.os ?? \"unknown\"\n\n\
         action main() {\n  \
         if script.os == \"linux\" { out.print \"on linux\" } else { out.print f\"on {script.os}\" }\n  \
         return script.arch\n\
         }\n\n\
         example script.os gives \"linux\"\n\
         example script.arch given {script: {arch: \"aarch64\"}} gives \"aarch64\"\n",
    );
    let checked = cotl().args(["check", &file]).ended();
    assert_eq!(checked.status.code(), Some(0), "{}", out(&checked));
    assert!(
        out(&checked).starts_with(&format!(
            "{file}:1:24: warning never_none: the fact `script.os` always has a value"
        )),
        "{}",
        out(&checked)
    );
    let tried = |options: &[&str]| {
        let ended = cotl()
            .args(["try", &format!("{file}:3")])
            .args(options)
            .ended();
        assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
        out(&ended)
    };
    assert_eq!(
        tried(&[]),
        format!("{file}:4: out.print \"on linux\"\ngives \"x86_64\"\nused 9 units, 1 call\n")
    );
    assert_eq!(
        tried(&["--assume", "script.os=\"macos\""]),
        format!("{file}:4: out.print \"on macos\"\ngives \"x86_64\"\nused 13 units, 1 call\n")
    );
}

/// A call says `deferred` where a step that was put off makes it: the step itself, an
/// action of the file that it uses, and a use beside others that it begins. The line
/// does not say it: a step that is done at once may stand on the line of a `defer`.
/// And an action that never gives fails for good, so no `retry` tries it again.
#[test]
fn a_call_that_is_tried_says_whether_it_was_put_off() {
    let scratch = Scratch::new("try-deferred");
    let file = scratch.file(
        "tidy.cotl",
        "action main() {\n  \
         out.print \"a\"; defer { out.print \"b\" }\n  \
         defer { _tidy }\n  \
         defer { _tidy each _ in [1, 2] concurrent 2 }\n  \
         _tidy\n  \
         script.fail \"no\" retry 3 else {\n    \
         out.print f\"{failed.final} {failed.message}\"\n  \
         }\n\
         }\n\n\
         action _tidy() {\n  out.print \"c\"\n}\n",
    );
    let tried = cotl().args(["try", "--json", &format!("{file}:1")]).ended();
    assert_eq!(tried.status.code(), Some(0), "{}", err(&tried));
    // What each call does, its line, and whether it says `deferred`.
    let calls: Vec<(String, u32, bool)> = out(&tried)
        .lines()
        .filter(|line| line.starts_with("{\"kind\": \"call\""))
        .map(|line| {
            let after = |name: &str| {
                let at = line.find(name).expect("the member") + name.len();
                line[at..]
                    .chars()
                    .take_while(|c| *c != ',' && *c != '}')
                    .collect::<String>()
            };
            let text = after("\"with\": {");
            let line_number = after("\"line\": ").parse().expect("a line");
            (text, line_number, line.ends_with(", \"deferred\": true}"))
        })
        .collect();
    let wanted = [
        ("\"text\": \"a\"", 2, false),
        ("\"text\": \"c\"", 12, false),
        // One call of what never gives, with a `retry 3` after it.
        ("\"message\": \"no\"", 6, false),
        ("\"text\": \"true no\"", 7, false),
        // The steps that were put off, the last first.
        ("\"text\": \"c\"", 12, true),
        ("\"text\": \"c\"", 12, true),
        ("\"text\": \"c\"", 12, true),
        ("\"text\": \"b\"", 2, true),
    ];
    let wanted: Vec<(String, u32, bool)> = wanted
        .iter()
        .map(|(text, line, deferred)| ((*text).to_owned(), *line, *deferred))
        .collect();
    assert_eq!(calls, wanted, "{}", out(&tried));
}

/// A value may be as deep as a file can make it, and it may hold its parts more than
/// once, so that it holds more than can be gone through. The tool writes the first
/// whole. Of the second it says that it does not write it, and what compares two of
/// them ends at the units of what is worked out.
#[test]
fn a_value_that_is_deep_or_holds_more_than_can_be_written_ends_the_tool() {
    let scratch = Scratch::new("deep");
    let file = scratch.file(
        "deep.cotl",
        "fn deep(n: int) {\n  let x = []\n  for _ in range(n) { set x = [x] }\n  return x\n}\n\n\
         fn wide(n: int) {\n  let x = [1]\n  for _ in range(n) { set x = [x, x] }\n  return x\n}\n\n\
         action nest(n: int) {\n  return deep(n)\n}\n\n\
         action rec(n: int) {\n  let r = {a: 1}\n  for _ in range(n) { set r = {a: r} }\n  return r\n}\n\n\
         action twice(n: int) {\n  return wide(n)\n}\n\n\
         action main() {\n  defer { out.print \"tidied\" }\n  out.print wide(40)\n  out.print \"after\"\n}\n",
    );
    let tried = |options: &[&str]| {
        let began = std::time::Instant::now();
        let ended = cotl().arg("try").args(options).ended();
        assert!(began.elapsed() < Duration::from_secs(60), "{options:?}");
        ended
    };
    let (nest, rec, twice) = (
        format!("{file}:13"),
        format!("{file}:17"),
        format!("{file}:23"),
    );

    // Two hundred thousand deep: a list in a list, and a record in a record.
    let ended = tried(&[&nest, "--assume", "n=200000"]);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    let written = out(&ended);
    let (written, used) = written.split_once('\n').expect("two lines");
    assert!(used.starts_with("used ") && used.ends_with(" units, 0 calls\n"));
    assert_eq!(written.len(), "gives ".len() + 2 * 200_001);
    assert!(written.starts_with("gives [[[[") && written.ends_with("]]]]"));
    let ended = tried(&[&rec, "--assume", "n=200000"]);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    let written = out(&ended);
    let (written, _) = written.split_once('\n').expect("two lines");
    assert_eq!(written.len(), "gives {a: 1}".len() + 5 * 200_000);
    assert!(written.starts_with("gives {a: {a: ") && written.ends_with("}}}}"));
    // As JSON it is longer than a text of a file may be, and is written.
    let ended = tried(&["--json", &rec, "--assume", "n=200000"]);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    let written = out(&ended);
    assert!(written.len() > 1 << 20);
    assert!(written.starts_with("{\"kind\": \"gives\", \"value\": {\"a\": {\"a\": "));

    // Forty times a list of itself twice: a million million elements.
    let why = "cotl try: a value that takes more than 64 MiB to write is not written";
    let ended = tried(&[twice.as_str(), "--assume", "n=40"]);
    assert_eq!(ended.status.code(), Some(2));
    assert_eq!(out(&ended), "");
    assert_eq!(err(&ended), format!("{why}\n"));
    // With --json what failed is the last line of the standard output, and the
    // only one here.
    let ended = tried(&["--json", twice.as_str(), "--assume", "n=40"]);
    assert_eq!(ended.status.code(), Some(2));
    assert_eq!(
        out(&ended),
        format!("{{\"kind\": \"error\", \"code\": \"failed\", \"message\": \"{why}\"}}\n")
    );
    assert_eq!(err(&ended), "");

    // A run that is worked out ends at the call that it cannot print, as failed with
    // the limit, and does its deferred steps.
    let began = std::time::Instant::now();
    let ended = cotl().args(["run", "--dry-run", &file]).ended();
    assert!(began.elapsed() < Duration::from_secs(60));
    assert_eq!(ended.status.code(), Some(1));
    assert_eq!(out(&ended), format!("{file}:28: out.print \"tidied\"\n"));
    assert_eq!(
        err(&ended),
        format!("{file}:29: limit: the call takes more than 64 MiB to write\n")
    );

    // Two such values of an example are not compared to their ends, and what a
    // finding writes of a value is cut.
    let file = scratch.file(
        "examples.cotl",
        "fn wide(n: int) {\n  let x = [1]\n  for _ in range(n) { set x = [x, x] }\n  return x\n}\n\n\
         example wide(40) gives wide(40)\n\
         example wide(12) gives [wide(12), 2]\n",
    );
    let began = std::time::Instant::now();
    let checked = cotl().args(["check", &file]).ended();
    assert!(began.elapsed() < Duration::from_secs(60));
    assert_eq!(checked.status.code(), Some(1));
    let lines: Vec<String> = out(&checked).lines().map(str::to_owned).collect();
    assert_eq!(lines.len(), 3, "{}", out(&checked));
    assert_eq!(
        lines[0],
        format!(
            "{file}:7:1: error bad_example: what the example gives is not compared with what it was to give: `limit`: the work passed the limit of 10000000 units"
        )
    );
    assert!(lines[1].starts_with(&format!(
        "{file}:8:1: error bad_example: the example gives [[[[[[[[[[[[[1], [1]], "
    )));
    assert!(lines[1].contains("…, and not [[[[[[[[[[[[[[1], [1]], "));
    assert!(
        lines[1].ends_with('…') && lines[1].len() < 2_300,
        "{}",
        lines[1].len()
    );
}

/// `cotl effects` lists, for each action that a file gives, each use of an action or
/// a fact that has an effect, with the arguments that are written and the most times
/// of the use where the text says it: through loops, the `for` of a call and a
/// `retry`, and through the actions, the functions and the `let`s of the file.
#[test]
fn the_effects_of_a_file_are_read_from_its_text() {
    let scratch = Scratch::new("effects");
    let file = scratch.file(
        "deploy.cotl",
        "let home = env(\"HOME\") ?? \"/\"\n\
         fn exists(path) = file.exists(path)\n\
         \n\
         action main(servers: list) {\n  \
         defer { file.remove \"/tmp/lock\" }\n  \
         proc.read [\"git\", \"describe\"] as version\n  \
         for server in servers take 3 {\n    \
         proc.run [\"rsync\", \"public/\", f\"{server}:/srv/{version}/\"] within=5m retry 2\n  \
         }\n  \
         for n in range(4) {\n    \
         for m in [1, 2] { file.write f\"{home}/{n}-{m}\" text=\"x\" }\n  \
         }\n  \
         proc.run [\"echo\", name] each name in [\"a\", \"b\", \"c\"] parallel 2\n  \
         while exists(\"/tmp/wait\") { wait 1s }\n  \
         for line in file.lines(\"log\") { _note line }\n  \
         _again 3\n\
         }\n\
         \n\
         action _note(text: text) {\n  out.print text\n}\n\
         \n\
         action _again(n: int) {\n  if n > 0 {\n    file.remove \"/tmp/x\"\n    _again n - 1\n  }\n}\n",
    );
    let listed = cotl().args(["effects", &file]).ended();
    assert_eq!(listed.status.code(), Some(0), "{}", err(&listed));
    let wanted = [
        "5: removes: file.remove \"/tmp/lock\"; in main; at most 1; deferred",
        "6: starts: proc.read [\"git\", \"describe\"]; in main; at most 1",
        // Three servers at most, each tried once more than twice.
        "8: starts: proc.run [\"rsync\", \"public/\", f\"{…}:/srv/{…}/\"] within=5m; in main; at most 9",
        // That it is used once more is decided by its own answer.
        "  command from the answer of proc.read (line 6), the argument servers",
        "  by the answer of proc.run (line 8), the argument servers",
        // The `let` is read where it is used: four times two.
        "1: reads: env(\"HOME\"); in main; at most 8",
        "11: writes: file.write f\"{…}/{…}-{…}\" text=\"x\"; in main; at most 8",
        "  path from env(\"HOME\")",
        "13: starts: proc.run [\"echo\", …]; in main; at most 3",
        // In a `while`, in a `for` over a stream, and in an action that reaches
        // itself, no text says how often.
        "2: reads: file.exists(…); in main",
        "  by file.exists(…)",
        "15: reads: file.lines(\"log\"); in main; at most 1",
        "20: prints: out.print …; in main",
        "  text from file.lines(\"log\")",
        "  by file.lines(\"log\")",
        "25: removes: file.remove \"/tmp/x\"; in main",
    ];
    let wanted: String = wanted
        .iter()
        .map(|line| match line.starts_with(' ') {
            true => format!("{line}\n"),
            false => format!("{file}:{line}\n"),
        })
        .collect();
    assert_eq!(out(&listed), wanted);

    let listed = cotl().args(["effects", "--json", &file]).ended();
    let mut lines: Vec<String> = out(&listed).lines().map(str::to_owned).collect();
    let named = format!("{{\"kind\": \"file\", \"file\": \"{file}\", \"role\": \"named\", ");
    assert!(lines.remove(0).starts_with(&named));
    // The last line counts those before it.
    assert_eq!(lines.len(), 12);
    assert_eq!(
        lines[11],
        r#"{"kind": "summary", "files": 1, "effects": 10, "errors": 0}"#
    );
    assert_eq!(
        lines[0],
        format!(
            "{{\"kind\": \"effect\", \"file\": \"{file}\", \"line\": 5, \"column\": 11, \"in\": \"main\", \"said\": \"file.remove \\\"/tmp/lock\\\"\", \"name\": \"file.remove\", \"effect\": [\"removes\"], \"with\": {{\"path\": \"/tmp/lock\"}}, \"computed\": [], \"deferred\": true, \"times\": 1}}"
        )
    );
    let answer = |name: &str, line: u32, column: u32| {
        format!(
            "{{\"said\": \"the answer of {name} (line {line})\", \"kind\": \"answer\", \"name\": \"{name}\", \"file\": \"{file}\", \"line\": {line}, \"column\": {column}}}"
        )
    };
    let (read, ran) = (answer("proc.read", 6, 3), answer("proc.run", 8, 5));
    let servers =
        "{\"said\": \"the argument servers\", \"kind\": \"argument\", \"name\": \"servers\"}";
    let sources = format!(
        "\"sources\": {{\"command\": {{\"from\": [{read}, {servers}]}}}}, \"by\": [{ran}, {servers}]"
    );
    let said = r#""proc.run [\"rsync\", \"public/\", f\"{…}:/srv/{…}/\"] within=5m""#;
    assert_eq!(
        lines[2],
        format!(
            "{{\"kind\": \"effect\", \"file\": \"{file}\", \"line\": 8, \"column\": 5, \"in\": \"main\", \"said\": {said}, \"name\": \"proc.run\", \"effect\": [\"starts\"], \"with\": {{\"within\": 300}}, \"computed\": [\"command\"], \"shape\": {{\"command\": {{\"list\": [{{\"written\": \"rsync\"}}, {{\"written\": \"public/\"}}, {{\"text\": [null, \":/srv/\", null, \"/\"]}}]}}}}, {sources}, \"times\": 9}}"
        )
    );
    assert!(lines[9].ends_with("\"computed\": []}"), "{}", lines[9]);
    // What may end the run stands once behind its uses.
    assert!(
        lines[10].starts_with("{\"kind\": \"fails\"") && lines[10].contains(&ran),
        "{}",
        lines[10]
    );

    // A file with an error has no list.
    let bad = scratch.file("bad.cotl", "action main() {\n  nothing.here 1\n}\n");
    let listed = cotl().args(["effects", &bad]).ended();
    assert_eq!(listed.status.code(), Some(2));
    assert!(
        out(&listed).starts_with(&format!("{bad}:2:")),
        "{}",
        out(&listed)
    );
}

/// The key and the value of a record that is built are computed for each element.
#[test]
fn the_effects_of_a_record_that_is_built_are_those_of_its_key_and_its_value() {
    let scratch = Scratch::new("effects-built");
    let file = scratch.file(
        "built.cotl",
        "let all = {(file.read(p)): env(p) for p in [\"a\", \"b\"]}\n\
         action main() {\n  out.print json.text(all)\n}\n",
    );
    let listed = cotl().args(["effects", &file]).ended();
    let listed = out(&listed);
    for wanted in [
        "1: reads: file.read(…); in main; at most 2",
        "1: reads: env(…); in main; at most 2",
    ] {
        assert!(listed.contains(wanted), "{wanted}\n{listed}");
    }
}

/// A use that is reached in several ways is listed once, with the times of the ways
/// added up, and a file whose parts use one another in very many ways is listed in
/// the time of its text.
///
/// One way after the other they would not be listed in years, so that the program ends at
/// all says it.
#[test]
fn the_effects_of_what_is_reached_in_several_ways_are_added_up() {
    let scratch = Scratch::new("effects-ways");
    // Sixty `let`s, each of the one before it twice: the first is read 2^60 times,
    // by as many ways. An action that is used twice does what it does twice.
    let mut text = String::from("let a0 = env(\"X\") ?? \"x\"\n");
    for n in 1..=60 {
        text.push_str(&format!("let a{n} = a{} + a{}\n", n - 1, n - 1));
    }
    text.push_str(
        "action _clean() {\n  file.remove \"/tmp/lock\"\n}\n\
         action main(yes: bool) {\n  \
         _clean\n  \
         if yes { _clean } else { defer { _clean } }\n  \
         out.print a60\n\
         }\n",
    );
    let file = scratch.file("ways.cotl", &text);
    let listed = cotl().args(["effects", &file]).ended();
    assert_eq!(listed.status.code(), Some(0), "{}", err(&listed));
    let wanted = [
        // Twice outside a `defer`, by the two steps that may use it, and once in one.
        "63: removes: file.remove \"/tmp/lock\"; in main; at most 2",
        "  by the argument yes",
        "63: removes: file.remove \"/tmp/lock\"; in main; at most 1; deferred",
        "  by the argument yes",
        "1: reads: env(\"X\"); in main; at most 1152921504606846976",
        "68: prints: out.print …; in main; at most 1",
        "  text from env(\"X\")",
    ];
    let wanted: String = wanted
        .iter()
        .map(|line| match line.starts_with(' ') {
            true => format!("{line}\n"),
            false => format!("{file}:{line}\n"),
        })
        .collect();
    assert_eq!(out(&listed), wanted);

    // Twenty thousand `let`s in a row, each of the one before it: no call stands
    // inside a call for each of them.
    let mut text = String::from("let b0 = env(\"X\") ?? \"x\"\n");
    for n in 1..=20_000 {
        text.push_str(&format!("let b{n} = b{}\n", n - 1));
    }
    text.push_str("action main() {\n  out.print b20000\n}\n");
    let file = scratch.file("row.cotl", &text);
    let listed = cotl().args(["effects", &file]).ended();
    assert_eq!(listed.status.code(), Some(0), "{}", err(&listed));
    assert_eq!(
        out(&listed),
        format!(
            "{file}:1: reads: env(\"X\"); in main; at most 1\n{file}:20003: prints: out.print …; in main; at most 1\n  text from env(\"X\")\n"
        )
    );

    // Functions that all reach one another: what they read is listed once each, and
    // no number of times is known.
    let mut text = String::new();
    for n in 0..40 {
        let others: Vec<String> = (0..40)
            .filter(|other| *other != n)
            .map(|other| format!("f{other}(n - 1)"))
            .collect();
        text.push_str(&format!(
            "fn f{n}(n: int) = if n <= 0 then len(env(\"K{n}\") ?? \"\") else {}\n",
            others.join(" + ")
        ));
    }
    text.push_str("action main() {\n  out.print text(f0(2))\n}\n");
    let file = scratch.file("ring.cotl", &text);
    let listed = cotl().args(["effects", &file]).ended();
    assert_eq!(listed.status.code(), Some(0), "{}", err(&listed));
    let lines: Vec<String> = out(&listed).lines().map(str::to_owned).collect();
    assert_eq!(lines.len(), 83, "{}", out(&listed));
    // Where each comes from would take longer to work out than a list may take.
    for (n, line) in lines[..80].iter().enumerate() {
        let listed = format!("{file}:{}: reads: env(\"K{}\"); in main", n / 2 + 1, n / 2);
        assert_eq!(*line, [&*listed, "  by anything"][n % 2]);
    }
    assert_eq!(lines[81..], ["  text from anything", "  by anything"]);
}

/// `--dry-run` works the run out and does nothing: each call is printed on the standard
/// output as a file writes it, where a run would do it, and gives `none` or what an
/// `--assume` says for its action. A fact is read, or is what an `--assume` says. No
/// time is waited, no program is started and no file is written.
#[test]
fn a_run_that_is_worked_out_does_nothing() {
    let scratch = Scratch::new("dry");
    let folder = scratch.0.to_str().unwrap();
    let script = scratch.script(&format!(
        "defer {{ out.print \"tidied\" }}\n  \
         proc.read [\"git\", \"describe\"] as version\n  \
         if file.exists(\"{folder}/nowhere\") {{ file.remove \"{folder}/nowhere\" }}\n  \
         wait 1h\n  \
         wait until file.exists(\"{folder}/never\") up to 10m else {{ out.print \"gave up\" }}\n  \
         proc.start [\"touch\", \"{folder}/started\"] output=\"read\" as log\n  \
         for line in proc.lines(log) {{ out.print line }}\n  \
         for line in script.lines {{ out.print f\"in: {{line}}\" }}\n  \
         file.write \"{folder}/written\" text=(version ?? \"unknown\")\n  \
         if version == \"v0\" {{ script.fail \"nothing to do\" status=3 }}\n  \
         out.print \"done\""
    ));
    let dry = |options: &[&str], input: &str| {
        let mut child = cotl()
            .args(["run", "--dry-run"])
            .args(options)
            .arg(&script)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .started();
        // A run that reads none of it may have ended by now.
        let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
        child.ended()
    };
    let lines = |numbered: &[(u32, &str)]| -> String {
        numbered
            .iter()
            .map(|(line, call)| format!("{script}:{line}: {call}\n"))
            .collect()
    };
    let read = "proc.read [\"git\", \"describe\"]";
    let start = format!("proc.start [\"touch\", \"{folder}/started\"] output=\"read\"");
    let began = Instant::now();

    // Each action gives `none`; the facts are read, and the standard input is, since
    // it is no terminal.
    let ended = dry(&[], "a\nb\n");
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(
        (out(&ended), err(&ended)),
        (
            lines(&[
                (3, read),
                (6, "out.print \"gave up\""),
                (7, &start),
                (9, "out.print \"in: a\""),
                (9, "out.print \"in: b\""),
                (
                    10,
                    &format!("file.write \"{folder}/written\" text=\"unknown\"")
                ),
                (12, "out.print \"done\""),
                (2, "out.print \"tidied\""),
            ]),
            String::new()
        )
    );

    // What is assumed for an action is what each use of it gives, and what is assumed
    // for a fact is the fact, for any arguments; a stream is given a list.
    let assumed = [
        "--assume",
        "proc.read=\"v1.2\"",
        "--assume",
        "file.exists=true",
        "--assume",
        "script.lines=[\"x\"]",
    ];
    let ended = dry(&assumed, "not read\n");
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(
        out(&ended),
        lines(&[
            (3, read),
            (4, &format!("file.remove \"{folder}/nowhere\"")),
            (7, &start),
            (9, "out.print \"in: x\""),
            (
                10,
                &format!("file.write \"{folder}/written\" text=\"v1.2\"")
            ),
            (12, "out.print \"done\""),
            (2, "out.print \"tidied\""),
        ])
    );

    // `script.fail` ends the run as it would, with its status and its line.
    let ended = dry(&["--assume", "proc.read=\"v0\""], "");
    assert_eq!(ended.status.code(), Some(3));
    assert!(out(&ended).ends_with(&lines(&[
        (11, "script.fail \"nothing to do\" status=3"),
        (2, "out.print \"tidied\""),
    ])));
    assert_eq!(err(&ended), format!("{script}:11: failed: nothing to do\n"));

    // Nothing was started and nothing written, and no time was waited.
    assert!(!scratch.0.join("started").exists() && !scratch.0.join("written").exists());
    assert!(
        began.elapsed() < Duration::from_secs(5),
        "{:?}",
        began.elapsed()
    );

    // A run that is worked out ends at 10,000 calls where its place sets no limit,
    // and says where.
    let turns = scratch.file(
        "turns.cotl",
        "action main() {\n  while true { out.print \"x\" }\n}\n",
    );
    let ended = cotl().args(["run", "--dry-run", &turns]).ended();
    assert_eq!(ended.status.code(), Some(1));
    assert_eq!(out(&ended).lines().count(), 10_000);
    assert_eq!(
        err(&ended),
        format!("{turns}:2: limit: the run passed the limit of 10000 calls\n")
    );

    // What is assumed names an action or a fact of the place, is a value as a file
    // writes one, and is said for a run with `--dry-run` alone.
    for (options, says) in [
        (
            &["--dry-run", "--assume", "nope=1"][..],
            "cotl run: --assume nope: the place `run` has no",
        ),
        (
            &["--dry-run", "--assume", "proc.read=[1,"][..],
            "cotl run: --assume proc.read: ",
        ),
        (
            &["--dry-run", "--assume", "proc.read=fails {x: 1}"][..],
            "cotl run: --assume: `proc.read`: a failure has no field `x`",
        ),
        (
            &["--dry-run", "--assume", "nope=fails \"x\""][..],
            "cotl run: --assume nope: the place `run` has no",
        ),
        (
            &[
                "--dry-run",
                "--assume",
                "env=\"x\"",
                "--assume",
                "env=fails \"x\"",
            ][..],
            "cotl run: --assume env is given twice",
        ),
        (
            &["--dry-run", "--assume", "proc.read"][..],
            "cotl run: --assume takes NAME=VALUE",
        ),
        (
            &["--dry-run", "--assume", "proc.read=env.HOME"][..],
            "cotl run: --assume proc.read: ",
        ),
        (
            &["--assume", "proc.read=1"][..],
            "cotl run: --assume says what a run with --dry-run",
        ),
    ] {
        let ended = cotl().arg("run").args(options).arg(&script).ended();
        assert_eq!(ended.status.code(), Some(2), "{options:?}");
        assert_eq!(out(&ended), "", "{options:?}");
        assert!(
            err(&ended).starts_with(says),
            "{options:?}: {}",
            err(&ended)
        );
    }
}

/// A failure that is assumed is the one that the host would tell of: of each use of an action or a
/// fact, of one call, and of a stream.
#[test]
fn a_dry_run_assumes_a_failure() {
    let code = "action main() { proc.read [\"who\"] retry 1 as who else { out.print f\"{failed.code} {failed.message}\" }\n\
                for line in file.lines(\"a\") { out.print line } }\n";
    for (assumed, printed, wrong, status) in [
        (
            ["proc.read=fails \"gone\"", "file.lines=[\"x\"]"],
            "1: proc.read [\"who\"]\n1: proc.read [\"who\"]\n1: out.print \"failed gone\"\n2: out.print \"x\"\n",
            "",
            0,
        ),
        (
            [
                "proc.read([\"who\"])=fails {code: \"exit\", message: \"3\", final: true}",
                "file.lines(\"a\")=fails {code: \"no_file\", message: \"none\"}",
            ],
            "1: proc.read [\"who\"]\n1: out.print \"exit 3\"\n",
            "2: no_file: none\n",
            1,
        ),
    ] {
        let options = ["--assume", assumed[0], "--assume", assumed[1]];
        let ended = cotl()
            .args(["run", "--dry-run"])
            .args(options)
            .args(["-e", code])
            .ended();
        let bare = |said: String| said.replace("-e:", "");
        assert_eq!(bare(out(&ended)), printed, "{assumed:?}");
        assert_eq!(bare(err(&ended)), wrong, "{assumed:?}");
        assert_eq!(ended.status.code(), Some(status), "{assumed:?}");
    }
}

/// `--place FILE` takes the place from a file. The file is read and run there: what
/// the place does not mount is an error of the file before a step is done, and its
/// limits are those of the run. The place may have less than `run`, and more in its
/// limits alone.
#[test]
fn a_place_of_a_file_has_less_than_run_and_mounts_no_more() {
    let scratch = Scratch::new("place");
    let less = scratch.file(
        "less.json",
        r#"{"place": "quiet", "level": 3, "packs": ["file", "files", "out", "script"],
            "only": ["file.exists", "file.glob", "out.*", "script.*"],
            "parallel": 2, "limits": {"list": 3}}"#,
    );
    let at = |place: &str, script: &str| cotl().args(["run", "--place", place, script]).ended();

    // A step that the place does not mount: nothing is done, also not the steps
    // before it, and `cotl check` at the same place finds the same.
    let marker = scratch.0.join("made");
    let starts = scratch.script(&format!(
        "out.print \"begun\"\n  if false {{ proc.run [\"touch\", \"{}\"] }}",
        marker.display()
    ));
    let ended = at(&less, &starts);
    let finding = format!(
        "{starts}:3:14: error not_here: the place `quiet` does not mount the action `proc.run`\n    \
         hint: it is of the pack `proc`, which the place does not have\n"
    );
    assert_eq!(ended.status.code(), Some(2));
    assert_eq!((out(&ended), err(&ended)), (String::new(), finding.clone()));
    let checked = cotl().args(["check", "--place", &less, &starts]).ended();
    assert_eq!(checked.status.code(), Some(1));
    assert!(out(&checked).starts_with(&finding), "{}", out(&checked));
    let ended = run(&starts, &[]);
    assert_eq!(
        (ended.status.code(), out(&ended)),
        (Some(0), "begun\n".into())
    );

    // The limits of the place are those of the run.
    let counts = scratch.file(
        "counts.cotl",
        "action main() {\n  out.print text(len([1, 2, 3]))\n  out.print text(len([1, 2, 3, 4]))\n}\n",
    );
    let ended = at(&less, &counts);
    assert_eq!(ended.status.code(), Some(1));
    assert_eq!(out(&ended), "3\n");
    assert_eq!(
        err(&ended),
        format!("{counts}:3: limit: 4 elements are over the limit of 3\n")
    );

    // A place with more than `run` has is not taken, and the message says what is
    // more. Nor is a file that is no place, or a pack that this host does not have.
    let more = scratch.file(
        "more.json",
        r#"{"place": "more", "level": 3,
            "packs": ["clock", "env", "file", "files", "proc", "out", "script"],
            "keeps": true, "parallel": 128, "limits": {"text": 99999999999}}"#,
    );
    let ended = at(&more, &counts);
    assert_eq!(ended.status.code(), Some(2));
    assert_eq!(
        (out(&ended), err(&ended)),
        (
            String::new(),
            format!(
                "cotl run: {more}: the place has more than the place `run`: it mounts `clock.at`; \
                 it mounts `clock.tick`; it keeps; `parallel` 128, past 64\n"
            )
        )
    );
    let other = scratch.file(
        "other.json",
        r#"{"place": "other", "level": 3, "packs": ["out", "net"]}"#,
    );
    for place in [other.as_str(), counts.as_str(), "/nowhere/place.json"] {
        let ended = at(place, &counts);
        assert_eq!(ended.status.code(), Some(2), "{place}");
        assert_eq!(out(&ended), "", "{place}");
        assert!(
            err(&ended).starts_with(&format!("cotl run: {place}: ")),
            "{}",
            err(&ended)
        );
    }
}

/// The person who runs a script raises its limits, by the place that the command line names.
/// A use beside others has them too, be it a thread's or a process's. The line of a script
/// raises none, and where both name the file the command line counts.
#[test]
fn the_command_line_raises_the_limits_and_a_script_does_not() {
    const MOST: u64 = i64::MAX as u64;
    let scratch = Scratch::new("raised");
    let place = |name: &str, limits: &str| {
        let text = format!(
            r#"{{"place": "{name}", "level": 3, "packs": ["file", "files", "out", "proc", "script"],
                "only": ["file.read", "file.lines", "out.*", "proc.*", "script.*"],
                "parallel": 4, "limits": {{{limits}}}}}"#
        );
        scratch.file(&format!("{name}.json"), &text)
    };
    let raised = place(
        "raised",
        r#""text": 70000000, "list": 1100000, "depth": 3000"#,
    );
    let most = place(
        "most",
        &format!(
            r#""text": {MOST}, "file": {MOST}, "list": {MOST}, "depth": {}, "kept": {MOST}"#,
            u32::MAX
        ),
    );
    let steps = r#"
fn deep(n) = if n == 0 then 0 else 1 + deep(n - 1)

action of_each(n: int) {
  let all = [x for x in range(0, 1000000 + n)]
  return [len(all), deep(70 * n)]
}

action main() {
  proc.run ["printf", "%068000000d", "0"] output="keep" as p
  out.print len(p.output)
  of_each n each n in [1, 2] parallel 2 as each_gave
  out.print json.text(each_gave)
}
"#;
    let silent = scratch.file("silent.cotl", steps);
    let gave = "68000000\n[[1000001, 70], [1000002, 140]]\n";
    for (place, how) in [
        (&raised, "threads"),
        (&raised, "processes"),
        (&raised, "turns"),
        (&most, "processes"),
    ] {
        let ended = cotl()
            .args(["run", "--place", place, "--parallel", how, &silent])
            .ended();
        assert_eq!((out(&ended), err(&ended)), (gave.into(), String::new()));
    }
    // Without it, the limits are those of `run`.
    let ended = run(&silent, &[]);
    assert_eq!((ended.status.code(), out(&ended)), (Some(1), String::new()));
    assert!(err(&ended).contains(": limit: "), "{}", err(&ended));

    // The line of the script names the same file: alone it raises nothing, and the host
    // says who does.
    let named = scratch.file("named.cotl", &format!("place \"raised.json\"\n{steps}"));
    let ended = run(&named, &[]);
    assert_eq!((ended.status.code(), out(&ended)), (Some(2), String::new()));
    assert_eq!(
        err(&ended),
        format!(
            "{named}:1:7: error not_here: the file `raised.json` cannot be taken as a place: \
             the place has more than the place `run`: `limits.text` 70000000, past 67108864; \
             `limits.list` 1100000, past 1000000; `limits.depth` 3000, past 64\n    \
             hint: `--place FILE` on the command line may raise `limits`, and the line of a \
             file may not\n"
        )
    );
    // So does `place run`, for which the command line gives another place.
    let of_run = scratch.file("of-run.cotl", &format!("place run\n{steps}"));
    for script in [&named, &of_run] {
        let ended = cotl().args(["run", "--place", &raised, script]).ended();
        assert_eq!((out(&ended), err(&ended)), (gave.into(), String::new()));
        let checked = cotl().args(["check", "--place", &raised, script]).ended();
        assert_eq!(checked.status.code(), Some(0), "{}", out(&checked));
    }

    // What was recorded with the limits raised is run again with them.
    let rows = scratch.0.join("rows").display().to_string();
    let begin = ["run", "--place", &raised];
    let ended = cotl()
        .args(begin)
        .args(["--record", &rows, &silent])
        .ended();
    assert_eq!((out(&ended), err(&ended)), (gave.into(), String::new()));
    let ended = cotl()
        .args(begin)
        .args(["--replay", &rows, &silent])
        .ended();
    assert_eq!((out(&ended), err(&ended)), (gave.into(), String::new()));
}

/// The paths of `globs.txt`, which `globs.py` made: a tree of files, and for each of
/// two thousand patterns what Python's `glob` finds in it. The two go through a tree
/// in different ways, and where they read a pattern the same way they find the same
/// paths.
#[test]
fn what_another_walk_of_a_pattern_finds() {
    let kept = include_str!("globs.txt");
    let scratch = Scratch::new("globs");
    // The script and the patterns stand beside the tree and not in it.
    let tree = scratch.0.join("tree");
    let mut patterns = String::new();
    for line in kept.lines() {
        if let Some(folder) = line.strip_prefix("folder ") {
            std::fs::create_dir_all(tree.join(folder)).unwrap();
        } else if let Some(file) = line.strip_prefix("file ") {
            std::fs::write(tree.join(file), "").unwrap();
        } else if let Some(pattern) = line.strip_prefix("pattern ") {
            patterns.push_str(pattern);
            patterns.push('\n');
        }
    }
    assert_eq!(patterns.lines().count(), 2000);
    let patterns = scratch.file("patterns.list", &patterns);
    let script = scratch.file(
        "walk.script",
        &format!(
            "action main() {{\n  for pattern in lines(file.read(\"{patterns}\")) {{\n    \
             out.print f\"pattern {{pattern}}\"\n    \
             for path in file.glob(pattern) {{ out.print f\" {{path}}\" }}\n  }}\n}}\n"
        ),
    );
    let ended = cotl().arg("run").arg(&script).current_dir(&tree).ended();
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    let found = out(&ended);
    let wanted = &kept[kept.find("pattern ").unwrap()..];
    // The first pattern that differs is shown, and not two thousand of them.
    let mut found_of = found.split("pattern ");
    for wanted in wanted.split("pattern ") {
        assert_eq!(found_of.next(), Some(wanted));
    }
    assert_eq!(found_of.next(), None);
}

#[test]
fn a_signal_reaches_the_program_that_a_step_waits_for() {
    assert!(RFC_0018.contains(
        "| `proc.run [\"sleep\", \"100\"] each n in [1, 2] parallel 2`, and INT after 1 s | 130, and no `sleep` runs |"
    ));
    let scratch = Scratch::new("sleep");
    let long = own_time(65);
    let script = scratch.script(
        &r#"proc.run ["sleep", "LONG"] each n in [1, 2] parallel 2"#.replace("LONG", &long),
    );
    let (ended, took) = signalled(&script, "INT", Duration::from_millis(500));
    assert_eq!(ended.status.code(), Some(130), "{}", err(&ended));
    assert!(took < Duration::from_secs(5), "{took:?}");
    assert_eq!(running(&format!("sleep {long}")), "", "a sleep still runs");
}

#[test]
fn a_file_with_an_error_does_nothing_and_ends_with_2() {
    let scratch = Scratch::new("error");
    let marker = scratch.0.join("made");
    let script = scratch.script(&format!(
        "file.write \"{}\" text=\"x\"\n  out.prnt \"oops\"",
        marker.display()
    ));
    let ended = run(&script, &[]);
    assert_eq!(ended.status.code(), Some(2));
    assert!(
        err(&ended).contains(
            ":3:3: error no_action: no action is named `out.prnt`\n    nearest: out.print"
        )
    );
    assert!(!marker.exists(), "a step was done");
    // A file that is not there, and one that is no text.
    assert_eq!(run("/nowhere/at/all.cotl", &[]).status.code(), Some(2));
    let binary = scratch.0.join("binary.cotl");
    std::fs::write(&binary, [0xff, 0xfe]).unwrap();
    assert_eq!(run(binary.to_str().unwrap(), &[]).status.code(), Some(2));
}

#[test]
fn an_example_of_a_used_file_that_does_not_hold_stops_the_script() {
    let scratch = Scratch::new("used-example");
    let marker = scratch.0.join("made");
    scratch.file("lib.cotl", "fn two() = 2\nexample two() gives 3\n");
    let script = scratch.file(
        "script.cotl",
        &format!(
            "use \"lib.cotl\" as lib\naction main() {{\n  file.write \"{}\" text=text(lib.two())\n}}\n",
            marker.display()
        ),
    );
    // The file that is used is read with its examples (RFC 0017): one that does not
    // hold is an error of the script, and nothing is done.
    assert!(RFC_0017.contains(
        "- **The used file is read at the place of the file that uses it,** with its examples computed. An error in it is an error of the file that uses it."
    ));
    let told = ":1:5: error bad_example: the file `lib.cotl` has an example that does not hold, at 2:1: the example gives 2, and not 3\n";
    let ended = run(&script, &[]);
    assert_eq!(ended.status.code(), Some(2));
    assert!(err(&ended).ends_with(told), "{}", err(&ended));
    assert!(!marker.exists(), "a step was done");
    let checked = cotl().args(["check", &script]).ended();
    assert_eq!(checked.status.code(), Some(1));
    assert!(out(&checked).contains(told), "{}", out(&checked));
    // With the example put right, the script runs.
    scratch.file("lib.cotl", "fn two() = 2\nexample two() gives 2\n");
    let ended = run(&script, &[]);
    assert_eq!((ended.status.code(), err(&ended)), (Some(0), String::new()));
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "2");
}

#[test]
fn the_words_are_the_arguments_and_the_usage_ends_with_2() {
    let scratch = Scratch::new("words");
    let script = scratch.file(
        "deploy.cotl",
        "#!/usr/bin/env -S cotl run\n# Builds the site and puts it on a server.\n\
         action main(server, dry: bool = false) {\n  out.print f\"{server} {dry}\"\n}\n",
    );
    let usage = "usage: deploy.cotl SERVER [--dry]\n  Builds the site and puts it on a server.\n  SERVER  text\n  --dry   bool, false without it\n";
    let none = run(&script, &[]);
    assert_eq!(none.status.code(), Some(2));
    assert_eq!(
        err(&none),
        format!("deploy.cotl: `server` is not given\n{usage}")
    );
    assert_eq!(out(&none), "");
    let help = run(&script, &["--help"]);
    assert_eq!(
        (help.status.code(), out(&help)),
        (Some(0), usage.to_owned())
    );
    let given = run(&script, &["web1", "--dry"]);
    assert_eq!(
        (given.status.code(), out(&given)),
        (Some(0), "web1 true\n".to_owned())
    );
}

#[test]
fn a_script_without_main_is_a_set_of_commands() {
    let scratch = Scratch::new("tasks");
    let script = scratch.file(
        "tasks.cotl",
        "# Says what it was given.\naction say(what = \"nothing\") {\n  out.print what\n}\n\n\
         # Fails.\naction stop() {\n  script.fail \"stopped\" status=9\n}\n\n\
         action _own() {\n}\n",
    );
    let list =
        "usage: tasks.cotl ACTION [WORD …]\n  say   Says what it was given.\n  stop  Fails.\n";
    let none = run(&script, &[]);
    assert_eq!((none.status.code(), err(&none)), (Some(2), list.to_owned()));
    let help = run(&script, &["--help"]);
    assert_eq!((help.status.code(), out(&help)), (Some(0), list.to_owned()));
    let wrong = run(&script, &["_own"]);
    assert_eq!(wrong.status.code(), Some(2));
    assert_eq!(
        err(&wrong),
        format!("tasks.cotl: no action is named `_own`\n{list}")
    );
    let said = run(&script, &["say", "this"]);
    assert_eq!(
        (said.status.code(), out(&said)),
        (Some(0), "this\n".to_owned())
    );
    // An action may have the name of a word that begins a step.
    let stopped = run(&script, &["stop"]);
    assert_eq!(stopped.status.code(), Some(9));
    assert!(
        err(&stopped).ends_with(":8: failed: stopped\n"),
        "{}",
        err(&stopped)
    );
    let usage = run(&script, &["say", "--help"]);
    assert_eq!(usage.status.code(), Some(0));
    assert!(out(&usage).starts_with("usage: tasks.cotl say [WHAT]\n"));
}

#[test]
fn a_program_reads_takes_input_and_writes_where_it_is_told() {
    let scratch = Scratch::new("io");
    let log = scratch.0.join("log");
    let script = scratch.script(&format!(
        r#"proc.read ["tr", "a-z", "A-Z"] input="piped in" pipe=[["rev"]] as back
  out.print back
  proc.read ["printf", "two\n\n"] raw=true as raw
  out.print len(raw)
  proc.run ["sh", "-c", "echo out; echo err >&2"] to="{log}" errors="output"
  proc.run ["sh", "-c", "echo more"] to="{log}" append=true
  out.print file.read("{log}") end=""
  proc.run ["sh", "-c", "echo hidden; echo shown >&2"] output="drop"
  proc.read ["sh", "-c", "echo $GREETING $HOME"] env={{GREETING: "hi", HOME: none}} as said
  out.print said
  proc.read ["pwd"] folder="/" as place
  out.print place
  proc.read ["sh", "-c", "printf partial; exit 4"] else {{
    out.print f"{{failed.code}} {{failed.result.exit_status}} {{failed.result.output}}"
  }}
  proc.run ["sleep", "30"] within=200ms else {{ out.print failed.code }}
  proc.read ["printf", "\\377"] else {{ out.print f"{{failed.code}} {{failed.final}}" }}"#,
        log = log.display()
    ));
    let ended = run(&script, &[]);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(
        out(&ended),
        "NI DEPIP\n5\nout\nerr\nmore\nhi\n/\nexit 4 partial\nlate\nnot_text true\n"
    );
    assert_eq!(err(&ended), "shown\n");
}

#[test]
fn the_packs_out_script_and_files_do_what_they_say() {
    let scratch = Scratch::new("packs");
    let folder = scratch.0.to_str().unwrap();
    let script = scratch.file(
        "packs.cotl",
        &format!(
            r#"action main() {{
  let dir = "{folder}"
  out.print f"{{path.name(script.path)}} {{script.dir == dir}} {{script.terminal}} {{script.os in ["linux", "macos"]}}"
  out.print json.text([1, "two"]) end="!\n"
  out.error "to the errors"
  file.mkdir path.join([dir, "a", "b"])
  file.write path.join([dir, "a", "b", "one.txt"]) text="first\n"
  file.write path.join([dir, "a", "b", "one.txt"]) text="second\n" append=true
  file.write path.join([dir, "a", "run.sh"]) text="x" mode="755"
  out.print f"{{file.is_dir(path.join([dir, "a"]))}} {{file.stat(path.join([dir, "a", "run.sh"])).mode}} {{file.stat(path.join([dir, "nothing"])) == none}}"
  file.copy path.join([dir, "a"]) to=path.join([dir, "c"])
  file.move path.join([dir, "c", "b", "one.txt"]) to=path.join([dir, "c", "two.txt"])
  out.print file.read(path.join([dir, "c", "two.txt"])) end=""
  out.print json.text(file.glob(path.join([dir, "**", "*.txt"])))
  out.print file.sha256(path.join([dir, "a", "run.sh"]))
  file.remove path.join([dir, "c"]) else {{ out.print failed.code }}
  file.remove path.join([dir, "c"]) recursive=true
  file.remove path.join([dir, "c"])
  file.copy path.join([dir, "nothing"]) to=path.join([dir, "d"]) else {{ out.print f"{{failed.code}} {{failed.final}}" }}
  file.copy path.join([dir, "a", "run.sh"]) to=path.join([dir, "a", "b"]) else {{ out.print failed.code }}
  out.print f"{{proc.which("sh") != none}} {{proc.which("no-such-program") == none}}"
  out.print len(script.input)
  script.fail status=7
}}
"#
        ),
    );
    let mut tool = cotl()
        .args(["run", &script])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .started();
    tool.stdin.take().unwrap().write_all(b"the input").unwrap();
    let ended = tool.ended();
    assert_eq!(
        out(&ended),
        format!(
            "packs.cotl true false true\n[1, \"two\"]!\ntrue 755 true\nfirst\nsecond\n\
             [\"{folder}/a/b/one.txt\", \"{folder}/c/two.txt\"]\n\
             2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881\n\
             io\nno_file true\nio\ntrue true\n9\n"
        )
    );
    // A status of the script's own, and no line where the message is empty.
    assert_eq!(err(&ended), "to the errors\n");
    assert_eq!(ended.status.code(), Some(7));
}

/// A step that makes a file in a folder that is missing names that folder, and not the
/// file, which is not there yet in any case.
#[test]
fn a_folder_that_is_missing_is_named_by_the_step_that_needs_it() {
    let scratch = Scratch::new("missing-folder");
    let folder = &scratch.0;
    std::fs::create_dir(folder.join("tree")).unwrap();
    std::fs::write(folder.join("one"), "1").unwrap();
    std::os::unix::fs::symlink("nowhere", folder.join("dead")).unwrap();
    let at = |name: &str| folder.join(name).display().to_string();
    for (step, says) in [
        (
            "file.copy \"ONE\" to=\"SUB/a\"",
            "the folder SUB is not there: `file.mkdir` makes it",
        ),
        (
            "file.copy \"TREE\" to=\"SUB/a\"",
            "the folder SUB is not there: `file.mkdir` makes it",
        ),
        (
            "file.move \"ONE\" to=\"SUB/a/b\"",
            "the folder SUB/a is not there: `file.mkdir` makes it",
        ),
        (
            "file.write \"SUB/a\" text=\"x\"",
            "the folder SUB is not there: `file.mkdir` makes it",
        ),
        (
            "file.write \"SUB/a\" text=\"x\" append=true",
            "the folder SUB is not there: `file.mkdir` makes it",
        ),
        // The source is what is missing, a file stands where the folder is to be, and a
        // link to nothing is no place where a folder can be made.
        ("file.copy \"SUB/a\" to=\"ONE\"", "SUB/a is not there"),
        ("file.write \"ONE/a\" text=\"x\"", "ONE/a is not there"),
        ("file.write \"DEAD/a\" text=\"x\"", "DEAD/a is not there"),
    ] {
        let put = |text: &str| {
            text.replace("ONE", &at("one"))
                .replace("TREE", &at("tree"))
                .replace("SUB", &at("sub"))
                .replace("DEAD", &at("dead"))
        };
        let script = scratch.script(&put(step));
        let ended = run(&script, &[]);
        assert_eq!(ended.status.code(), Some(1), "{step}");
        assert!(
            err(&ended).contains(&format!("no_file: {}\n", put(says))),
            "{step}: {}",
            err(&ended)
        );
    }
}

/// A file is not copied onto itself, by its path, by another name of it or by a link
/// to it, and a folder not to a path in itself: the copy fails with `io`, and nothing
/// is changed.
/// Before, the file was left empty and the action was done, and the folder was
/// copied into itself, a folder in a folder, until a path was too long.
#[test]
fn a_copy_onto_itself_or_into_itself_fails_and_changes_nothing() {
    assert!(RFC_0018.contains(
        "A file is not copied or moved onto itself, by its path or by another name of the same \
         file, and a folder is not copied to a path in itself: each is a failure, `io`, and \
         nothing is changed."
    ));
    let scratch = Scratch::new("itself");
    let folder = scratch.0.to_str().unwrap();
    scratch.file("one.txt", "twelve bytes");
    std::fs::hard_link(scratch.0.join("one.txt"), scratch.0.join("other.txt"))
        .expect("a second name of the file");
    std::os::unix::fs::symlink("one.txt", scratch.0.join("soft.txt")).expect("a link to the file");
    std::fs::create_dir_all(scratch.0.join("a/deep")).expect("the folders are made");
    scratch.file("a/in.txt", "x");
    std::os::unix::fs::symlink("a", scratch.0.join("link")).expect("a link to the folder");
    let script = scratch.file(
        "itself.cotl",
        &format!(
            r#"action main() {{
  let dir = "{folder}"
  let one = path.join([dir, "one.txt"])
  let a = path.join([dir, "a"])
  file.copy one to=one else {{ out.print f"{{failed.code}}: {{failed.message}}" }}
  file.copy one to=path.join([dir, "other.txt"]) else {{ out.print failed.code }}
  file.copy path.join([dir, "soft.txt"]) to=one else {{ out.print failed.code }}
  out.print file.read(one)
  file.copy a to=path.join([a, "b"]) else {{ out.print f"{{failed.code}}: {{failed.message}}" }}
  file.copy a to=path.join([a, "deep", "b"]) else {{ out.print failed.code }}
  file.copy a to=path.join([dir, "link", "b"]) else {{ out.print failed.code }}
  file.copy path.join([dir, "link", "deep", ".."]) to=path.join([a, "b"]) else {{ out.print failed.code }}
  file.copy a to="b" else {{ out.print failed.code }}
  file.copy a to=path.join([dir, "ab"])
  out.print file.read(path.join([dir, "ab", "in.txt"]))
}}
"#
        ),
    );
    // The folder that the tool runs in is the one that is copied: a path without a
    // folder before its name lies in it.
    let ended = cotl()
        .current_dir(scratch.0.join("a"))
        .args(["run", &script])
        .ended();
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(
        out(&ended),
        format!(
            "io: {folder}/one.txt is the file {folder}/one.txt itself\nio\nio\ntwelve bytes\n\
             io: {folder}/a/b lies in {folder}/a, the folder that is copied\nio\nio\nio\nio\n\
             x\n"
        )
    );
    // Nothing was made in the folder, and a folder beside it whose name begins with
    // its name is no part of it.
    let mut held: Vec<_> = std::fs::read_dir(scratch.0.join("a"))
        .expect("the folder is read")
        .map(|entry| entry.expect("an entry").file_name())
        .collect();
    held.sort();
    assert_eq!(held, ["deep", "in.txt"]);
    assert_eq!(
        std::fs::read_dir(scratch.0.join("a/deep"))
            .expect("the folder is read")
            .count(),
        0
    );
    assert!(scratch.0.join("ab/deep").is_dir());
}

/// A file is not moved onto itself either. Of a file with two names the system leaves
/// both and says that it is done, and the action said so as well.
#[test]
fn a_move_onto_itself_fails_and_changes_nothing() {
    let scratch = Scratch::new("onto");
    let folder = scratch.0.to_str().unwrap();
    scratch.file("one.txt", "twelve bytes");
    std::fs::hard_link(scratch.0.join("one.txt"), scratch.0.join("other.txt"))
        .expect("a second name of the file");
    // Where the case of a name counts for nothing, as on macOS, the file is there under
    // its first name still.
    let any_case = scratch.0.join("One.txt").exists();
    let script = scratch.file(
        "onto.cotl",
        &format!(
            r#"action main() {{
  let one = path.join(["{folder}", "one.txt"])
  let other = path.join(["{folder}", "other.txt"])
  file.move one to=other else {{ out.print f"{{failed.code}}: {{failed.message}}" }}
  file.move one to=one else {{ out.print failed.code }}
  out.print f"{{file.read(one)}} {{file.read(other)}}"
  file.move one to=path.join(["{folder}", "ONE.txt"])
  out.print f"{{file.exists(one)}} {{file.read(path.join(["{folder}", "ONE.txt"]))}}"
}}
"#
        ),
    );
    let ended = run(&script, &[]);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(
        out(&ended),
        format!(
            "io: {folder}/other.txt is the file {folder}/one.txt itself\nio\n\
             twelve bytes twelve bytes\n{any_case} twelve bytes\n"
        )
    );
}

/// `file.copy` follows a link at `from`, to a folder as to a file, and copies a link in
/// a folder as the link that it is. `file.move` moves the link.
#[test]
fn a_copy_follows_the_link_that_it_is_given_and_a_move_takes_it() {
    assert!(RFC_0018.contains(
        "`file.copy` follows a link at `from`, and copies the file or the folder that it leads \
         to; `file.move` moves the link itself."
    ));
    let scratch = Scratch::new("links");
    let folder = scratch.0.to_str().unwrap();
    std::fs::create_dir(scratch.0.join("a")).expect("the folder is made");
    scratch.file("a/in.txt", "x");
    let link = |to: &str, at: &str| {
        std::os::unix::fs::symlink(to, scratch.0.join(at)).expect("a link");
    };
    link("in.txt", "a/inner");
    link("a", "to_folder");
    link("a/in.txt", "to_file");
    let script = scratch.file(
        "links.cotl",
        &format!(
            r#"action main() {{
  file.copy "{folder}/to_folder" to="{folder}/copied"
  file.copy "{folder}/to_file" to="{folder}/copied.txt"
  file.move "{folder}/to_folder" to="{folder}/moved"
  file.move "{folder}/to_file" to="{folder}/moved.txt"
}}
"#
        ),
    );
    let ended = run(&script, &[]);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    let kind = |at: &str| {
        let about = std::fs::symlink_metadata(scratch.0.join(at)).expect("it is there");
        let kind = about.file_type();
        (kind.is_dir(), kind.is_file(), kind.is_symlink())
    };
    assert_eq!(kind("copied"), (true, false, false));
    assert_eq!(kind("copied/in.txt"), (false, true, false));
    assert_eq!(kind("copied/inner"), (false, false, true));
    assert_eq!(kind("copied.txt"), (false, true, false));
    assert_eq!(kind("moved"), (false, false, true));
    assert_eq!(kind("moved.txt"), (false, false, true));
    assert!(scratch.0.join("a/in.txt").is_file());
}

#[test]
fn a_started_program_is_ended_with_the_run() {
    assert!(RFC_0018.contains(
        "| `proc.start [\"sleep\", \"100\"]`, then the end of the steps | 0, and `sleep` no longer runs |"
    ));
    let scratch = Scratch::new("started");
    let long = own_time(1);
    let script = r#"proc.start ["sleep", "LONG"]"#.replace("LONG", &long);
    let ended = run(&scratch.script(&script), &[]);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(running(&format!("sleep {long}")), "");

    // Whatever it started is ended with it: its group is sent the signal.
    assert!(RFC_0018.contains(
        "| `proc.start [\"sh\", \"-c\", \"sleep 100 & wait\"]`, then the end of the steps | 0, and neither `sh` nor `sleep` runs |"
    ));
    let long = own_time(2);
    let script = r#"proc.start ["sh", "-c", "sleep LONG & wait"]"#.replace("LONG", &long);
    let ended = run(&scratch.script(&script), &[]);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(running(&format!("sleep {long}")), "");

    // Also what a program left in its group when it ended itself, and also when the
    // run has failed. What was started with `stay` runs on: it is given no output of
    // the script here, which it would hold open for as long as it runs.
    let (left, stays, started) = (own_time(3), own_time(4), own_time(5));
    let script = scratch.script(&format!(
        "proc.start [\"sh\", \"-c\", \"sleep {left} &\"] as launcher\n  \
         proc.wait launcher as ended\n  \
         out.print json.text(ended)\n  \
         proc.start [\"sleep\", \"{stays}\"] stay=true output=\"drop\" errors=\"drop\"\n  \
         proc.start [\"sleep\", \"{started}\"]\n  \
         fail \"no\""
    ));
    let ended = run(&script, &[]);
    assert_eq!(ended.status.code(), Some(1));
    assert_eq!(out(&ended), "{\"exit_status\": 0}\n");
    assert_eq!(running(&format!("sleep ({left}|{started})")), "");
    let stays = running(&format!("sleep {stays}"));
    assert_eq!(stays.lines().count(), 1, "{stays}");
    // The number stands first on the line, and on macOS alone on it.
    let pid = stays.split_whitespace().next().unwrap();
    assert!(Command::new("kill").arg(pid).status().unwrap().success());
}

#[test]
fn a_started_program_is_ended_when_a_signal_ends_the_run() {
    let scratch = Scratch::new("started-int");
    let long = own_time(6);
    let script = scratch.script(&format!(
        "proc.start [\"sh\", \"-c\", \"sleep {long} & wait\"] as server\n  \
         proc.wait server"
    ));
    let (ended, took) = signalled(&script, "INT", Duration::from_millis(400));
    assert_eq!(ended.status.code(), Some(130), "{}", err(&ended));
    assert_eq!(err(&ended), "");
    assert!(took < Duration::from_secs(4), "{took:?}");
    assert_eq!(running(&format!("sleep {long}")), "");
}

#[test]
fn a_started_program_is_waited_for_and_stopped() {
    let scratch = Scratch::new("stop");
    let (sleeper, stubborn, both) = (own_time(7), own_time(8), own_time(9));
    let script = scratch.file(
        "stop.cotl",
        &r#"action main() {
  proc.start ["sh", "-c", "exit 3"] as three
  proc.wait three else { out.print f"{failed.code} {json.text(failed.result)}" }
  proc.wait three ok=[3] as ended
  out.print json.text(ended)
  proc.stop three as stopped
  out.print json.text(stopped)

  proc.start ["sleep", "SLEEPER"] as sleeper
  proc.wait sleeper within=100ms else { out.print f"{failed.code}: {failed.message}" }
  proc.stop sleeper signal="INT" as stopped
  out.print json.text(stopped)
  proc.stop sleeper as again
  out.print json.text(again)
  proc.wait sleeper else { out.print f"{failed.code} {json.text(failed.result)}" }

  # One that does not end at TERM is sent KILL after `within`, with its group.
  proc.start ["sh", "-c", "trap '' TERM; echo ready; sleep STUBBORN & wait"] output="read" as stubborn
  for line in proc.lines(stubborn) take 1 { out.print line }
  proc.stop stubborn within=300ms as killed
  out.print json.text(killed)

  # With a `pipe`, the status is that of the last, and the group is all of them.
  proc.start ["sh", "-c", "sleep BOTH; exit 4"] pipe=[["sh", "-c", "cat; exit 5"]] as both
  proc.stop both as stopped
  out.print json.text(stopped)

  proc.stop {pid: 1} else { out.print failed.code }
  proc.wait {pid: three.pid + 100000000} else { out.print failed.code }
  proc.stop three signal="NONE" else { out.print failed.code }
}
"#
        .replace("SLEEPER", &sleeper)
        .replace("STUBBORN", &stubborn)
        .replace("BOTH", &both),
    );
    let began = Instant::now();
    let ended = run(&script, &[]);
    assert_eq!(
        out(&ended),
        "exit {\"exit_status\": 3}\n{\"exit_status\": 3}\n{\"exit_status\": 3}\n\
         late: sleep took longer than the step waits\n\
         {\"signal\": \"INT\"}\n{\"signal\": \"INT\"}\nsignal {\"signal\": \"INT\"}\n\
         ready\n{\"signal\": \"KILL\"}\n\
         {\"signal\": \"TERM\"}\n\
         bad_arguments\nbad_arguments\nbad_arguments\n",
        "{}",
        err(&ended)
    );
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    let took = began.elapsed();
    assert!(took < Duration::from_secs(4), "{took:?}");
    assert_eq!(running(&format!("sleep ({sleeper}|{stubborn}|{both})")), "");
}

/// A stop ends also what a program of the group is starting at that moment, which a signal to
/// the group passes over: always on macOS, and now and then on Linux. So no stop has to wait
/// for KILL, and KILL leaves nothing.
#[test]
fn what_a_program_is_starting_ends_with_it() {
    let scratch = Scratch::new("starting");
    let long = own_time(93);
    let script = scratch.file(
        "starting.cotl",
        &r#"action main() {
  let many = ["sh", "-c", "for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do sleep LONG & done; wait"]
  let slow = 0
  for n in range(40) {
    for signal in ["TERM", "KILL"] {
      proc.start many as one
      wait 0.5ms * n
      let from = clock.now
      proc.stop one signal=signal
      if clock.now - from > 4s { set slow += 1 }
    }
  }
  out.print slow
}
"#
        .replace("LONG", &long),
    );
    let ended = run(&script, &[]);
    assert_eq!(out(&ended), "0\n", "{}", err(&ended));
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(running(&format!("sleep {long}")), "");
}

/// `proc.stop_pid` ends one process that the run did not start, by its number, and
/// nothing beside it.
#[test]
fn a_process_is_ended_by_its_number() {
    let scratch = Scratch::new("stop-pid");
    let (sleeper, under) = (own_time(91), own_time(92));
    let script = scratch.file(
        "stop.cotl",
        &r#"action main() {
  # A program of its own, which no step waits for.
  proc.read ["sh", "-c", "sleep SLEEPER >/dev/null 2>&1 & echo $!"] as told
  let pid = int(told)
  let from = clock.now
  proc.stop_pid pid as gave
  out.print f"{json.text(gave)} {clock.now - from < 2s}"
  # It has ended, which is no failure.
  proc.stop_pid pid as gave
  out.print json.text(gave)

  # One that does not end at TERM is sent KILL after `within`, also in a `defer`.
  proc.read ["sh", "-c", "trap '' TERM; (while :; do sleep 0.02; done) >/dev/null 2>&1 & echo $!"] as deaf
  _defers int(deaf)

  # The group of a process is none of its matter, nor is what it started.
  proc.read ["sh", "-c", "sh -c 'sleep UNDER & wait' >/dev/null 2>&1 & echo $!"] as parent
  while true {
    proc.run ["pgrep", "-f", "^sleep UNDER"] ok=[0, 1] output="keep" as found
    if found.output != "" { break }
    wait 10ms
  }
  proc.stop_pid int(parent)
  proc.read ["pgrep", "-f", "^sleep UNDER"] as child
  out.print "it runs on"
  proc.stop_pid int(child) signal="KILL"

  # What a run started is ended so as well, and its status is there.
  proc.start ["sleep", "SLEEPER"] as mine
  proc.stop_pid mine.pid signal="INT"
  proc.wait mine else { out.print json.text(failed.result) }
}

action _defers(pid: int) {
  let from = clock.now
  defer {
    proc.stop_pid pid within=300ms
    let took = clock.now - from
    out.print f"{took >= 300ms} {took < 3s}"
  }
  out.print "the steps"
}
"#
        .replace("SLEEPER", &sleeper)
        .replace("UNDER", &under),
    );
    let ended = run(&script, &[]);
    assert_eq!(
        out(&ended),
        "{} true\n{}\nthe steps\ntrue true\nit runs on\n{\"signal\": \"INT\"}\n",
        "{}",
        err(&ended)
    );
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(running(&format!("sleep ({sleeper}|{under})")), "");
}

/// `proc.wait_pid` waits for a process that the run did not start, by its number, and does
/// nothing to it.
#[test]
fn a_process_is_waited_for_by_its_number() {
    let scratch = Scratch::new("wait-pid");
    let long = own_time(94);
    let script = scratch.file(
        "wait.cotl",
        &r#"action main() {
  # A program of its own, which ends once its file is there.
  proc.read ["sh", "-c", "(while ! [ -e end ]; do sleep 0.02; done; : > ended) >/dev/null 2>&1 & echo $!"] folder=script.dir as told
  let pid = int(told)
  # It runs on past `within`, and a time of nothing asks whether it runs.
  let from = clock.now
  proc.wait_pid pid within=200ms else { out.print f"{failed.code} {clock.now - from >= 200ms}" }
  proc.wait_pid pid within=0s else {
    out.print f"{failed.code}: {replace(failed.message, text(pid), "PID")}"
  }
  let ended = path.join(script.dir, "ended")
  out.print file.exists(ended)
  file.write path.join(script.dir, "end") text=""
  proc.wait_pid pid as gave
  out.print f"{json.text(gave)} {file.exists(ended)}"
  # It has ended, which is no failure.
  proc.wait_pid pid within=0s as gave
  out.print json.text(gave)

  # One of this run is waited for so as well, and its status is there.
  proc.start ["sh", "-c", "exit 3"] as mine
  proc.wait_pid mine.pid
  proc.wait mine else { out.print json.text(failed.result) }

  # Several at once, and in a deferred step.
  proc.read ["sh", "-c", "for n in 1 2; do sleep 0.3 >/dev/null 2>&1 & echo $!; done"] as both
  defer {
    _ends int(n) each n in lines(both) parallel 2
    out.print "both have ended"
  }
  out.print "the steps"

  # It was sent no signal, and runs when the script has ended.
  proc.read ["sh", "-c", "sleep LONG >/dev/null 2>&1 & echo $!"] as other
  proc.wait_pid int(other) within=100ms else { out.print failed.code }
}

action _ends(pid: int) {
  proc.wait_pid pid within=20s
  proc.wait_pid pid within=0s
}
"#
        .replace("LONG", &long),
    );
    let ended = run(&script, &[]);
    assert_eq!(
        out(&ended),
        "late true\nlate: process PID took longer than the step waits\nfalse\n{} true\n{}\n\
         {\"exit_status\": 3}\nthe steps\nlate\nboth have ended\n",
        "{}",
        err(&ended)
    );
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    let on = running(&format!("sleep {long}"));
    let pid = on.split(' ').next().unwrap_or_default();
    let stop = scratch.script(&format!("proc.stop_pid {pid} signal=\"KILL\""));
    assert_eq!(run(&stop, &[]).status.code(), Some(0), "it runs on: {on:?}");
}

#[test]
fn a_number_that_is_no_process_of_another_is_bad_arguments() {
    let scratch = Scratch::new("stop-pid-wrong");
    let script = scratch.file(
        "wrong.cotl",
        r#"action main() {
  proc.read ["sh", "-c", "echo $PPID"] as host
  let zero = len("")
  for pid in [zero - 5, zero, zero + 1, zero + 2147483648, int(host)] {
    proc.stop_pid pid else {
      # The number of the host may stand inside another one, as 14748 does in 2147483647.
      let said = if pid == int(host) then replace(failed.message, trim(host), "HOST") else failed.message
      out.print f"{failed.code}: {said}"
    }
  }
  proc.stop_pid int(host) signal="NONE" else { out.print failed.code }
  for pid in [zero + 1, int(host)] {
    proc.wait_pid pid else { out.print f"{failed.code}: {replace(failed.message, trim(host), "HOST")}" }
  }
}
"#,
    );
    let ended = run(&script, &[]);
    let of = "bad_arguments: `pid` of `proc.stop_pid` is from 2 to 2147483647, and this is";
    assert_eq!(
        out(&ended),
        format!(
            "{of} -5\n{of} 0\n{of} 1\n{of} 2147483648\n\
             bad_arguments: process HOST is this host itself\nbad_arguments\n\
             bad_arguments: `pid` of `proc.wait_pid` is from 2 to 2147483647, and this is 1\n\
             bad_arguments: process HOST is this host itself\n"
        ),
        "{}",
        err(&ended)
    );
    assert_eq!(ended.status.code(), Some(0));
}

/// A program and its number are two things, each with an action, and the finding for one
/// that is given to the other names it.
#[test]
fn a_program_and_its_number_are_told_apart() {
    let scratch = Scratch::new("stop-hints");
    let check = |script: &str| {
        Command::new(env!("CARGO_BIN_EXE_cotl"))
            .args(["check", script])
            .ended()
    };
    let script = scratch.file(
        "mixed.cotl",
        r#"action main(n: int) {
  proc.start ["true"] as p
  proc.stop 12
  proc.stop_pid {pid: 12}
  proc.stop_pid "12"
  proc.stop_pid 1
  proc.wait 12
}
"#,
    );
    let said = out(&check(&script));
    assert!(
        said.contains("\n    hint: `proc.wait_pid` takes an int as `pid`\n"),
        "{said}"
    );
    let (by_number, by_program) = (
        "takes a record, and this is an int\n    hint: `proc.stop_pid` takes an int as `pid`\n",
        "\n    hint: `proc.stop` takes a record as `program`\n",
    );
    let number = "\n    hint: `int(t)` reads an int from a text\n";
    assert!(
        said.contains(by_number) && said.contains(by_program),
        "{said}"
    );
    assert!(said.contains(number), "{said}");
    assert!(
        said.contains("is from 2 to 2147483647, and this is 1\n"),
        "{said}"
    );
    // What is worked out is told in the same way.
    let script = scratch.file(
        "named.cotl",
        r#"action main(n: int) {
  proc.start ["true"] as p
  proc.stop n
  proc.stop_pid p
  proc.stop_pid file.read("a.pid")
}
"#,
    );
    let said = out(&check(&script));
    assert!(
        said.contains(by_number) && said.contains(by_program),
        "{said}"
    );
    assert!(said.contains(number), "{said}");
}

/// Where the system does not let the host signal the process, the step fails at once.
/// Where it has no file that stands for a process, as before Linux 5.3, the host knows
/// the process by its number and its beginning, and fails where it is told of neither.
#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn a_process_is_held_by_what_the_system_has_for_it() {
    let scratch = Scratch::new("stop-pid-held");
    let script = scratch.file(
        "held.cotl",
        r#"action main() {
  proc.start ["sh", "-c", "trap '' TERM; echo ready; while :; do sleep 0.02; done"] output="read" as p
  for line in proc.lines(p) take 1 { }
  let from = clock.now
  proc.stop_pid p.pid within=200ms else {
    out.print f"{failed.code}: {replace(failed.message, text(p.pid), "PID")}"
    stop
  }
  proc.wait p else { out.print f"{json.text(failed.result)} {clock.now - from >= 200ms}" }
}
"#,
    );
    let Some(ended) = run_where_no_signal_is_let_through(&scratch, &script) else {
        common::not_run("this machine has no bwrap that makes a sandbox");
        return;
    };
    assert_eq!(
        out(&ended),
        "refused: the system does not let this host send process PID a signal, and it runs on\n",
        "{}",
        err(&ended)
    );
    let not_built = 38;
    for (more, says) in [
        ("--proc /proc", "{\"signal\": \"KILL\"} true\n"),
        (
            "",
            "io: process PID: the system does not say which process has the number\n",
        ),
    ] {
        let calls = [(OPEN_PROCESS, not_built)];
        let ended = run_without_calls(&scratch, &script, &calls, more).expect("as before");
        assert_eq!(out(&ended), says, "{}", err(&ended));
    }
    // One that is waited for by its number is looked at there, as long as it runs. It is no
    // child of the host: the system tells the host of the end of those.
    let script = scratch.file(
        "waited.cotl",
        r#"action main() {
  let from = clock.now
  proc.read ["sh", "-c", "sleep 0.5 > /dev/null 2>&1 & echo $!"] as told
  let pid = int(told)
  proc.wait_pid pid within=100ms else {
    out.print f"{failed.code}: {replace(failed.message, text(pid), "PID")}"
    if failed.code == "io" { stop }
  }
  proc.wait_pid pid
  out.print f"ended {clock.now - from >= 500ms}"
}
"#,
    );
    for (more, says) in [
        (
            "--proc /proc",
            "late: process PID took longer than the step waits\nended true\n",
        ),
        (
            "",
            "io: process PID: the system does not say which process has the number\n",
        ),
    ] {
        let calls = [(OPEN_PROCESS, not_built)];
        let ended = run_without_calls(&scratch, &script, &calls, more).expect("as before");
        assert_eq!(out(&ended), says, "{}", err(&ended));
    }
}

/// A program of a `pipe` that left the group of its start is not reached by a signal
/// to the group. The host holds its number, and ends it by that.
#[test]
#[cfg(target_os = "linux")]
fn a_program_that_left_its_group_is_ended_by_its_own_number() {
    let scratch = Scratch::new("left-the-group");
    // `setsid` makes the second program the leader of a group of its own, and the
    // program says so before the script goes on: a signal that came before it left
    // would end it with its group. A host that waits for it without an end of its
    // own is done when the program has slept, so this test ends in either case.
    let script = scratch.file(
        "stop.cotl",
        r#"action main() {
  proc.start ["sleep", "61.98720"] pipe=[["setsid", "sh", "-c", "echo left; exec sleep 61.98721"]] output="read" as both
  for line in proc.lines(both) take 1 { out.print line }
  proc.stop both within=300ms as stopped
  out.print json.text(stopped)
}
"#,
    );
    let began = Instant::now();
    let ended = run(&script, &[]);
    assert_eq!(
        out(&ended),
        "left\n{\"signal\": \"KILL\"}\n",
        "{}",
        err(&ended)
    );
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert!(
        began.elapsed() < Duration::from_secs(20),
        "{:?}",
        began.elapsed()
    );

    // The same at the end of a run, which ends what it started: TERM, and KILL
    // after five seconds.
    let script = scratch.file(
        "end.cotl",
        r#"action main() {
  proc.start ["sleep", "61.98722"] pipe=[["setsid", "sh", "-c", "echo left; exec sleep 61.98723"]] output="read" as both
  for line in proc.lines(both) take 1 { out.print line }
}
"#,
    );
    let began = Instant::now();
    let ended = run(&script, &[]);
    assert_eq!(out(&ended), "left\n", "{}", err(&ended));
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert!(
        began.elapsed() < Duration::from_secs(30),
        "{:?}",
        began.elapsed()
    );
}

#[test]
fn the_lines_of_a_started_program_are_taken_as_they_come() {
    assert!(RFC_0018.contains(
        "| `proc.start [\"yes\"] output=\"read\" as y`, then `for line in proc.lines(y) take 2 { out.print line }` | 0, with two lines `y`, and `yes` no longer runs |"
    ));
    let scratch = Scratch::new("yes-lines");
    let word = format!("y{}", own_time(10));
    let script = scratch.script(
        &"proc.start [\"yes\", \"WORD\"] output=\"read\" as y\n  \
          for line in proc.lines(y) take 2 { out.print line }"
            .replace("WORD", &word),
    );
    let ended = run(&script, &[]);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(out(&ended), format!("{word}\n{word}\n"));
    assert_eq!(running(&format!("yes {word}")), "");

    // The build of the specification: the lines of both streams in the order of
    // writing, the status from `proc.wait`, and the failure of the script.
    let script = scratch.file(
        "build.cotl",
        r#"action main() {
  proc.start ["sh", "-c", "echo one; echo error: two; echo error: three >&2; sleep 0.2; echo four; exit 2"] output="read" errors="output" as build
  let errors = 0
  for line in proc.lines(build) where line matches re"error:" {
    set errors += 1
    out.print line
  }
  proc.wait build ok=[0, 2]
  if errors > 0 { fail f"{errors} lines with an error" }
}
"#,
    );
    let ended = run(&script, &[]);
    assert_eq!(out(&ended), "error: two\nerror: three\n");
    assert!(
        err(&ended).ends_with(":9: failed: 2 lines with an error\n"),
        "{}",
        err(&ended)
    );
    assert_eq!(ended.status.code(), Some(1));

    // A second `for` goes on where the first left; a line comes when it is written
    // and not when the program ends; after `proc.wait` they are there still, and after
    // `proc.stop` there is none; and a program that the run does not read has no lines.
    let long = own_time(11);
    let script = scratch.file(
        "lines.cotl",
        &r#"action main() {
  proc.start ["sh", "-c", "echo a; echo b; echo c; sleep LONG"] output="read" as p
  for line in proc.lines(p) take 1 { out.print line }
  for line in proc.lines(p) take 2 { out.print f"then {line}" }
  proc.stop p
  for line in proc.lines(p) { out.print "never" }

  proc.start ["sh", "-c", "echo d; echo e"] output="read" as q
  proc.wait q
  for line in proc.lines(q) { out.print f"after {line}" }

  proc.start ["sh", "-c", "printf 'f\\r\\n\\ng'"] pipe=[["cat"]] output="read" as r
  for line in proc.lines(r) { out.print f"[{line}]" }

  proc.start ["true"] as shown
  _lines(shown) else { out.print failed.code }
  _lines({pid: 1}) else { out.print failed.code }

  proc.start ["printf", "ok\n\\377\\376\nnot reached\n"] output="read" as bytes
  _lines(bytes)
}

action _lines(program: record) {
  for line in proc.lines(program) { out.print line }
}
"#
        .replace("LONG", &long),
    );
    let ended = run(&script, &[]);
    assert_eq!(
        out(&ended),
        "a\nthen b\nthen c\nafter d\nafter e\n[f]\n[]\n[g]\nnot_there\nnot_there\nok\n",
        "{}",
        err(&ended)
    );
    assert!(
        err(&ended).ends_with(":24: bad_input: a line of what the program wrote is not UTF-8\n"),
        "{}",
        err(&ended)
    );
    assert_eq!(ended.status.code(), Some(1));
    assert_eq!(running(&format!("sleep {long}")), "");
}

/// A `proc.wait` in the middle of a `for` over the lines of the program takes none of them
/// away, whether it asks if the program still runs or waits for its end.
#[test]
fn a_wait_leaves_the_lines_to_the_for() {
    let scratch = Scratch::new("wait-lines");
    let script = scratch.script(
        r#"proc.start ["sh", "-c", "for i in 1 2 3 4; do echo $i; sleep 0.1; done"] output="read" as p
  for line in proc.lines(p) {
    proc.wait p within=0s else { out.print f"{line} {failed.code}" }
  }
  proc.start ["seq", "1", "300000"] output="read" as q
  let n = 0
  for line in proc.lines(q) {
    set n += 1
    if n == 1 { proc.wait q }
  }
  out.print n"#,
    );
    let ended = run(&script, &[]);
    assert_eq!(
        out(&ended),
        "1 late\n2 late\n3 late\n4 late\n300000\n",
        "{}",
        err(&ended)
    );
    assert_eq!(ended.status.code(), Some(0));

    // The host reads nothing ahead of a loop that is in the middle of the lines, however
    // long its steps take: a program without an end waits for it, and nothing is let go.
    let word = format!("y{}", own_time(30));
    let script = scratch.script(
        &r#"proc.start ["yes", "WORD"] output="read" as y
  let n = 0
  for line in proc.lines(y) take 1000 {
    set n += 1
    if n == 1 {
      proc.wait y within=0s else pass
      wait 500ms
    }
  }
  out.print n"#
            .replace("WORD", &format!("{word}{}", "x".repeat(100_000))),
    );
    let ended = run(&script, &[]);
    assert_eq!(out(&ended), "1000\n", "{}", err(&ended));
    assert_eq!(running(&format!("yes {word}")), "");
}

/// While a step waits, what a program writes is kept up to the most that a text may hold.
/// Only a `for` that goes on to what was let go fails.
#[test]
fn a_wait_keeps_no_more_lines_than_a_text_may_hold() {
    // 70 lines of a million bytes, of which 67 are kept.
    let much = r#"proc.start ["sh", "-c", "l=$(head -c 999999 /dev/zero | tr '\\0' x); i=0; while [ $i -lt 70 ]; do echo $l; i=$((i+1)); done"] output="read" as p
  let n = 0
"#;
    let scratch = Scratch::new("wait-much");
    let run_of = |steps: &str| run(&scratch.script(&format!("{much}  {steps}")), &[]);
    let told = "limit: what the program wrote while no `for` took its lines is more than a text may hold here, 67108864 bytes, and the lines after those were let go\n";

    // One that is in the middle of the lines, and one that begins after the wait.
    for steps in [
        "for line in proc.lines(p) {\n    set n += 1\n    if n == 1 { proc.wait p }\n    out.print n\n  }",
        "proc.wait p\n  for line in proc.lines(p) {\n    set n += 1\n    out.print n\n  }",
    ] {
        let ended = run_of(steps);
        assert!(err(&ended).ends_with(told), "{steps}: {}", err(&ended));
        // The first line of the first form was taken before the wait.
        let last = out(&ended).lines().last().unwrap_or("").to_owned();
        assert!(last == "67" || last == "68", "{steps}: {last}");
        assert_eq!(ended.status.code(), Some(1), "{steps}");
    }

    // A script that goes on to none of them ends as it would.
    for steps in [
        "for line in proc.lines(p) {\n    proc.wait p\n    break\n  }\n  out.print \"done\"",
        "for line in proc.lines(p) take 1 { }\n  proc.wait p\n  out.print \"done\"",
        "proc.wait p\n  for line in proc.lines(p) take 60 { }\n  out.print \"done\"",
    ] {
        let ended = run_of(steps);
        assert_eq!(out(&ended), "done\n", "{steps}: {}", err(&ended));
        assert_eq!(ended.status.code(), Some(0), "{steps}");
    }
}

/// What a shell begins a program with that is to leave its group: macOS has no `setsid`.
const APART: &str = if cfg!(target_os = "linux") {
    "setsid"
} else {
    "perl -e 'use POSIX; setsid; exec @ARGV'"
};

/// A step that is ended ends all that its programs started: what lost its parent on the
/// way, what does not mind TERM, and what left the group.
#[test]
fn a_step_that_is_ended_ends_what_its_programs_started() {
    let scratch = Scratch::new("kin");
    let long = own_time(31);
    let forms = [
        format!("sleep {long} & wait"),
        format!("sh -c 'sleep {long} & wait' & wait"),
        format!("{APART} sleep {long} & wait"),
        format!("sleep {long} & sleep {long} | sleep {long}"),
    ];
    for form in &forms {
        for how in ["proc.run", "proc.read"] {
            let script = scratch.script(&format!(
                "{how} [\"sh\", \"-c\", \"{form}\"] within=200ms else {{ out.print failed.code }}"
            ));
            let began = Instant::now();
            let ended = run(&script, &[]);
            assert_eq!(out(&ended), "late\n", "{form}: {}", err(&ended));
            assert_eq!(running(&format!("sleep {long}")), "", "{how}: {form}");
            // The end of what it started is looked for, and not waited for up to KILL.
            assert!(began.elapsed() < Duration::from_secs(4), "{how}: {form}");
        }
    }

    // One that starts a program after the other is in the middle of that, below the
    // program of the step and further down. It is stopped before it is looked under. The
    // C library puts TERM off while it starts a process, so one more may begin as it ends,
    // which has no parent then: one at the most, where a dozen begin during a look.
    let starts = format!("for i in $(seq 3000); do sleep {long} & done; wait");
    for line in [starts.clone(), format!("sh -c '{starts}' & wait")] {
        let script = scratch.script(&format!(
            "proc.run [\"sh\", \"-c\", \"{line}\"] output=\"drop\" errors=\"drop\" within=100ms else {{ out.print failed.code }}"
        ));
        for _ in 0..4 {
            let ended = run(&script, &[]);
            assert_eq!(out(&ended), "late\n", "{line}: {}", err(&ended));
            let left = running(&format!("sleep {long}"));
            for process in left.lines().filter_map(|line| line.split(' ').next()) {
                let _ = Command::new("kill").args(["-KILL", process]).status();
            }
            assert!(left.lines().count() <= 1, "{line}: {left}");
        }
    }

    // What does not mind TERM is sent KILL after its while, though its parent has ended.
    let deaf = format!("sh -c 'trap \\\"\\\" TERM; while :; do sleep 0.1; done; : {long}' & wait");
    let script = scratch.script(&format!(
        "proc.run [\"sh\", \"-c\", \"{deaf}\"] within=200ms else {{ out.print failed.code }}"
    ));
    let began = Instant::now();
    let ended = run(&script, &[]);
    assert_eq!(out(&ended), "late\n", "{}", err(&ended));
    assert!(began.elapsed() > Duration::from_secs(5));
    assert_eq!(running(&format!(": {long}")), "");
}

/// So does a run that a signal ends: one that a process sent to the host alone, and a
/// second one that ends all at once.
#[test]
fn a_signal_that_ends_a_run_ends_what_its_step_started() {
    let scratch = Scratch::new("kin-signal");
    let long = own_time(32);
    let there = scratch.0.join("there");
    let line = format!("{APART} sleep {long} & : > {}; wait", there.display());
    let script = scratch.script(&format!("proc.run [\"sh\", \"-c\", \"{line}\"]"));
    let (ended, took) = ended_once_there(&script, &there, &[]);
    assert_eq!(ended.status.code(), Some(143));
    assert!(took < Duration::from_secs(4), "{took:?}");
    assert_eq!(running(&format!("sleep {long}")), "");

    std::fs::remove_file(&there).unwrap();
    let deaf = format!(
        "sh -c 'trap \\\"\\\" TERM; : > {}; while :; do sleep 0.1; done; : {long}' & wait",
        there.display()
    );
    let script = scratch.script(&format!("proc.run [\"sh\", \"-c\", \"{deaf}\"]"));
    let (ended, took) = ended_once_there(&script, &there, &[300]);
    assert_eq!(ended.status.code(), Some(143));
    assert!(took < Duration::from_secs(4), "{took:?}");
    assert_eq!(running(&format!(": {long}")), "");

    // What takes a while to end, when the program itself has ended already, is waited for,
    // and no longer than it takes: nothing tells the host of its end.
    std::fs::remove_file(&there).unwrap();
    let late = scratch.file(
        "late.sh",
        &format!(
            "trap 'sleep 0.5; exit' TERM\n: > {}\nwhile :; do sleep 0.05; done\n",
            there.display()
        ),
    );
    let script = scratch.script(&format!(
        "proc.run [\"sh\", \"-c\", \"sh {late} {long} & wait\"]"
    ));
    let (ended, took) = ended_once_there(&script, &there, &[]);
    assert_eq!(ended.status.code(), Some(143));
    let between = Duration::from_millis(500)..Duration::from_secs(4);
    assert!(between.contains(&took), "{took:?}");
    assert_eq!(running(&format!("late.sh {long}")), "");
}

/// A ctrl+c goes to the group of the script without the host, which sends it on to what a
/// program started and has left that group.
#[test]
#[cfg(target_os = "linux")]
fn a_ctrl_c_reaches_what_left_the_group() {
    use std::io::Write;

    let scratch = Scratch::new("kin-ctrl-c");
    let long = own_time(33);
    let there = scratch.0.join("there");
    // The program takes a while to end by the signal, as `make` does.
    let line = format!(
        "trap 'sleep 0.3; exit 1' INT; setsid sleep {long} & : > {}; wait",
        there.display()
    );
    let file = scratch.script(&format!("proc.run [\"sh\", \"-c\", \"{line}\"]"));
    let mut terminal = command("script")
        .args([
            "-qec",
            &format!("{} run {file}", env!("CARGO_BIN_EXE_cotl")),
            "/dev/null",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .started();
    let began = Instant::now();
    while !there.exists() {
        assert!(
            began.elapsed() < Duration::from_secs(30),
            "it did not begin"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    std::thread::sleep(Duration::from_millis(100));
    let mut keys = terminal.stdin.take().unwrap();
    keys.write_all(b"\x03").unwrap();
    let ended = terminal.ended();
    assert_eq!(ended.status.code(), Some(130), "{}", out(&ended));
    assert_eq!(running(&format!("sleep {long}")), "");
}

#[test]
fn the_lines_of_a_file_and_of_the_standard_input_are_taken_one_at_a_time() {
    assert!(RFC_0018.contains(
        "| `for line in script.lines { out.print line }`, with an input of the two lines `a` and `b` | 0, with those two lines |"
    ));
    let scratch = Scratch::new("lines");
    let with_input = |script: &str, input: &[u8]| {
        let mut tool = cotl()
            .args(["run", script])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .started();
        tool.stdin.take().unwrap().write_all(input).unwrap();
        tool.ended()
    };
    let script = scratch.script("for line in script.lines { out.print line }");
    let ended = with_input(&script, b"a\nb\n");
    assert_eq!(
        (ended.status.code(), out(&ended)),
        (Some(0), "a\nb\n".into())
    );

    // A function of a file that is used is no fact, whatever name the file has here:
    // the loop goes through the list that it gives.
    scratch.file("mine.cotl", "fn lines(path) = [path, \"of mine\"]\n");
    let script = scratch.file(
        "names.cotl",
        "use \"mine.cotl\" as file\naction main() {\n  for line in file.lines(\"a\") { out.print line }\n}\n",
    );
    let ended = run(&script, &[]);
    assert_eq!(out(&ended), "a\nof mine\n", "{}", err(&ended));

    // The text of the input is what the lines left, and after it there is no line.
    let script = scratch.script(
        "for line in script.lines take 1 { out.print f\"first {line}\" }\n  \
         out.print json.text(script.input)\n  \
         for line in script.lines { out.print \"never\" }\n  \
         out.print len(script.input)",
    );
    let ended = with_input(&script, b"one\ntwo\nthree");
    assert_eq!(
        (ended.status.code(), out(&ended)),
        (Some(0), "first one\n\"two\\nthree\"\n9\n".into()),
        "{}",
        err(&ended)
    );

    let notes = scratch.file("notes.txt", "a\r\nb\n\nlast");
    std::fs::write(scratch.0.join("bytes.txt"), b"ok\n\xff\xfe\nnot reached\n").unwrap();
    let script = scratch.file(
        "file.cotl",
        &format!(
            r#"action main() {{
  for line in file.lines("{notes}") {{ out.print f"[{{line}}]" }}
  for line in file.lines("{notes}") where line != "" take 2 {{ out.print line }}
  let long = 0
  for line in file.lines("{notes}") {{
    if len(line) > 1 {{ break }}
    set long += 1
  }}
  out.print long
  _lines("no-such-file") else {{ out.print failed.code }}
  _lines("{folder}") else {{ out.print failed.code }}
  _lines("{folder}/bytes.txt")
}}

action _lines(path) {{
  for line in file.lines(path) {{ out.print line }}
}}
"#,
            folder = scratch.0.display()
        ),
    );
    let ended = run(&script, &[]);
    assert_eq!(
        out(&ended),
        "[a]\n[b]\n[]\n[last]\na\nb\n3\nnot_there\nnot_there\nok\n",
        "{}",
        err(&ended)
    );
    assert!(
        err(&ended).ends_with(&format!(
            ":16: bad_input: a line of {}/bytes.txt is not UTF-8\n",
            scratch.0.display()
        )),
        "{}",
        err(&ended)
    );
    assert_eq!(ended.status.code(), Some(1));
}

#[test]
fn a_signal_ends_a_run_that_waits_for_a_line_or_never_waits() {
    let scratch = Scratch::new("line-int");
    // The standard input stays open and gives nothing.
    let script = scratch.script(
        "defer { out.print \"tidied\" }\n  \
         for line in script.lines { out.print line }",
    );
    for reads in [
        "for line in script.lines { out.print line }",
        "out.print script.input",
    ] {
        let script = scratch.script(&format!("defer {{ out.print \"tidied\" }}\n  {reads}"));
        let mut tool = cotl()
            .args(["run", &script])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .started();
        let held_open = tool.stdin.take().unwrap();
        common::takes_signals(tool.id());
        std::thread::sleep(Duration::from_millis(300));
        let sent = Command::new("kill")
            .args(["-INT", &tool.id().to_string()])
            .status()
            .unwrap();
        assert!(sent.success());
        let ended = tool.ended();
        drop(held_open);
        assert_eq!(ended.status.code(), Some(130), "{reads}: {}", err(&ended));
        assert_eq!(
            (out(&ended), err(&ended)),
            ("tidied\n".into(), String::new())
        );
    }
    let _ = script;

    // A run whose steps are each answered at once takes the signal between two of
    // them.
    let script = scratch.script(
        "defer { out.print \"tidied\" }\n  \
         while true { out.print \"\" end=\"\" }",
    );
    let (ended, took) = signalled(&script, "TERM", Duration::from_millis(300));
    assert_eq!(ended.status.code(), Some(143), "{}", err(&ended));
    assert_eq!(
        (out(&ended), err(&ended)),
        ("tidied\n".into(), String::new())
    );
    assert!(took < Duration::from_secs(4), "{took:?}");
}

#[test]
fn a_program_of_uses_side_by_side_has_no_standard_input() {
    let scratch = Scratch::new("beside-input");
    let with_input = |script: &str| {
        let mut tool = cotl()
            .args(["run", script])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .started();
        tool.stdin
            .take()
            .unwrap()
            .write_all(b"the input\n")
            .unwrap();
        tool.ended()
    };
    let ended = with_input(&scratch.script(r#"proc.run ["cat"]"#));
    assert_eq!(
        (ended.status.code(), out(&ended)),
        (Some(0), "the input\n".into())
    );
    let ended = with_input(&scratch.script(r#"proc.run ["cat"] each n in [1, 2] parallel 2"#));
    assert_eq!((ended.status.code(), out(&ended)), (Some(0), String::new()));
    // A started program has none either.
    let ended = with_input(
        &scratch.script("proc.start [\"cat\"] as cat\n  proc.wait cat\n  out.print \"ended\""),
    );
    assert_eq!(
        (ended.status.code(), out(&ended)),
        (Some(0), "ended\n".into())
    );
}

#[test]
fn started_programs_that_have_ended_are_held_up_to_a_number() {
    let scratch = Scratch::new("held");
    // Eighty programs that end at once. A program that has ended and that the host
    // has not awaited is one that `ps` shows with a Z. The line is one that the `ps`
    // of Linux and that of macOS both take.
    let script = scratch.file(
        "held.cotl",
        r#"action main() {
  let all = []
  for n in range(80) {
    proc.start ["true"] as one
    set all += [one]
  }
  wait 500ms
  proc.read ["sh", "-c", "ps -A -o ppid=,stat= | grep -c '^ *'$PPID'  *Z'"] ok=[0, 1] as held
  out.print held
  # One that was let go is still known by what it ended with.
  proc.wait all[0] as first
  proc.stop all[79] as last
  out.print f"{first.exit_status} {last.exit_status}"
}
"#,
    );
    let ended = run(&script, &[]);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(out(&ended), "64\n0 0\n", "{}", err(&ended));
}

/// `file.stat` tells of a link itself, and with `follow` of what it leads to at last.
#[test]
fn what_a_link_leads_to_is_told_where_it_is_followed() {
    let scratch = Scratch::new("follow");
    let folder = scratch.0.to_str().unwrap();
    std::fs::create_dir(scratch.0.join("d")).unwrap();
    std::fs::write(scratch.0.join("d/f"), "four").unwrap();
    for (to, name) in [
        ("d", "to-d"),
        ("to-d/f", "to-f"),
        ("to-f", "again"),
        ("nowhere", "lost"),
    ] {
        std::os::unix::fs::symlink(to, scratch.0.join(name)).unwrap();
    }
    let script = scratch.script(&format!(
        "for name in [\"to-d\", \"to-f\", \"again\", \"lost\", \"d/f\", \"none\"] {{\n    \
           let path = \"{folder}/\" + name\n    \
           let own = file.stat(path)\n    \
           let led = file.stat(path, follow=true)\n    \
           out.print f\"{{name}} {{if own == none then \"-\" else own.kind}} {{if led == none then \"-\" else led.kind}}\"\n  \
         }}\n  \
         out.print f\"{{file.stat(\"{folder}/again\", true).size}}\""
    ));
    let ended = cotl().args(["run", &script]).ended();
    assert_eq!(err(&ended), "");
    assert_eq!(
        out(&ended),
        "to-d link dir\nto-f link file\nagain link file\nlost link -\nd/f file file\nnone - -\n4\n"
    );
}

/// A trial and a run that is worked out assume a value for a call with its arguments. A use
/// that fits none of them ends either with the status 2, and nothing in the file takes that:
/// what was assumed for some calls is never read from the machine for another.
#[test]
fn what_is_assumed_for_a_call_is_for_the_uses_that_fit() {
    let scratch = Scratch::new("calls");
    let secret = scratch.file("secret.txt", "of this machine\n");
    let file = scratch.file(
        "read.cotl",
        &format!(
            "action main() {{\n  \
             defer {{ out.print \"tidied\" }}\n  \
             let a = file.read(\"a.txt\")\n  \
             proc.read [\"git\", \"status\"] folder=a as status\n  \
             out.print f\"{{a}}: {{status}}\"\n  \
             let s = file.read(\"{secret}\") ?? \"none\"\n  \
             out.print s\n}}\n"
        ),
    );
    let head = format!("{file}:1");
    let known = [
        "--assume",
        "file.read(\"a.txt\")=\"sub\"",
        "--assume",
        "proc.read([\"git\", \"status\"], folder=\"sub\") = \"clean\"",
    ];
    let whole = [&known[..], &["--assume", "file.read=\"other\""]].concat();
    let missed = format!(
        "{file}:6: not_assumed: nothing is given for `file.read(\"{secret}\")`, only for \
         `file.read(\"a.txt\")`: `file.read` alone gives a value for every other call\n"
    );

    let tried = |options: &[&str]| cotl().arg("try").args(options).arg(&head).ended();
    let ended = tried(&whole);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert!(
        out(&ended).starts_with(&format!(
            "{file}:4: proc.read [\"git\", \"status\"] folder=\"sub\"\n\
             {file}:5: out.print \"sub: clean\"\n\
             {file}:7: out.print \"other\"\n\
             {file}:2: out.print \"tidied\"\n"
        )),
        "{}",
        out(&ended)
    );
    let before = format!(
        "{file}:4: proc.read [\"git\", \"status\"] folder=\"sub\"\n{file}:5: out.print \"sub: clean\"\n"
    );
    let ended = tried(&known);
    assert_eq!(ended.status.code(), Some(2));
    assert_eq!((out(&ended), err(&ended)), (before.clone(), missed.clone()));
    let ended = tried(&[&["--json"], &known[..]].concat());
    assert_eq!(ended.status.code(), Some(2));
    let said = out(&ended);
    assert_eq!(said.lines().count(), 3, "{said}");
    let last = said.lines().last().unwrap_or_default();
    assert!(
        last.starts_with("{\"kind\": \"error\"") && last.contains("not_assumed: nothing is given"),
        "{last}"
    );

    let dry = |options: &[&str]| {
        let mut run = cotl();
        run.args(["run", "--dry-run"]).args(options).arg(&file);
        run.ended()
    };
    let ended = dry(&whole);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert!(
        out(&ended).ends_with("out.print \"other\"\n") || out(&ended).contains("\"other\""),
        "{}",
        out(&ended)
    );
    let ended = dry(&known);
    assert_eq!(ended.status.code(), Some(2), "{}", out(&ended));
    assert_eq!((out(&ended), err(&ended)), (before, missed));
    assert!(!out(&ended).contains("of this machine"));

    // The same for an action, which no `else` takes.
    let other = scratch.file(
        "other.cotl",
        "action main() {\n  \
         defer { out.print script.input }\n  \
         proc.read [\"b\"] retry 2 as said else { out.print \"else\" }\n  \
         out.print said\n}\n",
    );
    let ended = cotl()
        .args([
            "run",
            "--dry-run",
            "--assume",
            "proc.read([\"a\"])=1",
            &other,
        ])
        .ended();
    // The call is told of, and nothing behind it.
    let call = format!("{other}:3: proc.read [\"b\"]\n");
    assert_eq!((ended.status.code(), out(&ended)), (Some(2), call.clone()));
    let missed = format!("{other}:3: not_assumed: nothing is given for `proc.read [\"b\"]`");
    assert!(err(&ended).starts_with(&missed), "{}", err(&ended));
    // Nothing of the machine is read from there on: what stands in the standard input is
    // left to who reads it behind.
    let ended = std::process::Command::new("sh")
        .args([
            "-c",
            "printf left | { \"$@\"; cat; }",
            "sh",
            env!("CARGO_BIN_EXE_cotl"),
        ])
        .args([
            "run",
            "--dry-run",
            "--assume",
            "proc.read([\"a\"])=1",
            &other,
        ])
        .ended();
    assert_eq!(out(&ended), call + "left");

    // What is wrong with a call is told before anything is worked out.
    for command in [&["try"][..], &["run", "--dry-run"]] {
        for (assumed, says) in [
            (
                &["file.read(path=\"a\")=1"][..],
                "`path` of `file.read` stands first, without its name",
            ),
            (
                &["proc.read([\"a\"])=1", "proc.read(folder=\"b\")=2"],
                "may be one call",
            ),
            (&["file.reed(\"a\")=1"], "no action and no fact"),
            (&["file.read(x)=1"], "written values"),
            (
                &["file.read(\"a\")=1", "file.read(\"a\")=2"],
                "is given twice",
            ),
            (&["file.read(\"a\"=1"], "--assume takes NAME=VALUE"),
        ] {
            let mut ran = cotl();
            ran.args(command);
            for one in assumed {
                ran.args(["--assume", one]);
            }
            ran.arg(if command[0] == "try" { &head } else { &file });
            let ended = ran.ended();
            assert_eq!(ended.status.code(), Some(2), "{command:?} {assumed:?}");
            assert_eq!(out(&ended), "");
            let first = err(&ended).lines().next().unwrap_or_default().to_owned();
            assert!(
                first.starts_with(&format!("cotl {}: ", command[0])) && first.contains(says),
                "{command:?} {assumed:?}: {first}"
            );
        }
    }
}

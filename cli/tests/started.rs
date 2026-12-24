//! What the tests of the tool share for a program that they start: the program is
//! held to a time, and it ends with the test. These tests hold that, with programs
//! of the system in the place of the tool.

use std::io::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

mod common;

use common::{Printed, Starts, nothing_reads, unread};

/// Whether a number is that of a process, be it one that has ended and that nothing
/// has awaited.
fn is_a_process(pid: u32) -> bool {
    let pid = libc::pid_t::try_from(pid).expect("the number of a process");
    // SAFETY: `kill` takes two numbers and touches no memory of the test. With the
    // signal 0 it sends nothing, and says whether the process is there.
    unsafe { libc::kill(pid, 0) == 0 }
}

#[test]
fn a_program_that_a_test_lets_go_of_is_ended_and_awaited() {
    let sleeps = Command::new("sleep").arg("30").started();
    let pid = sleeps.id();
    assert!(is_a_process(pid));
    let before = Instant::now();
    drop(sleeps);
    assert!(!is_a_process(pid));
    assert!(before.elapsed() < Duration::from_secs(10));
}

#[test]
fn how_a_program_ended_and_what_it_wrote_come_back() {
    let ended = Command::new("sh")
        .args(["-c", "cat; echo out; echo err >&2; exit 3"])
        .ended();
    assert_eq!(ended.status.code(), Some(3));
    assert_eq!(
        (ended.stdout, ended.stderr),
        (b"out\n".to_vec(), b"err\n".to_vec())
    );

    // Such a command reads nothing, whatever the tests themselves read.
    let ended = Command::new("sh")
        .args(["-c", "test /dev/stdin -ef /dev/null && echo nothing"])
        .ended();
    assert_eq!(ended.stdout, b"nothing\n");

    // With something to read, which a command that is ended at once is given.
    let (reads, mut writes) = std::io::pipe().expect("a pipe");
    writes.write_all(b"read\n").expect("the pipe takes it");
    drop(writes);
    let ended = Command::new("cat").ended_reading(reads);
    assert_eq!(
        (ended.status.code(), ended.stdout),
        (Some(0), b"read\n".to_vec())
    );

    // More than a pipe holds, on both pipes at a time.
    let ended = Command::new("sh")
        .args([
            "-c",
            "head -c 300000 /dev/zero; head -c 300000 /dev/zero >&2",
        ])
        .ended();
    assert_eq!((ended.stdout.len(), ended.stderr.len()), (300_000, 300_000));
}

#[test]
fn the_status_of_a_program_is_given_without_what_it_wrote() {
    let mut shell = Command::new("sh")
        .args(["-c", "echo kept; exit 7"])
        .stdout(Stdio::piped())
        .started();
    assert_eq!(shell.status().code(), Some(7));
    // What it wrote is still in its pipe.
    assert_eq!(shell.ended().stdout, b"kept\n");
}

#[test]
fn what_a_program_reads_is_closed_before_it_is_waited_for() {
    let reads = Command::new("cat")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .started();
    let ended = reads.ended_within(Duration::from_secs(20));
    assert_eq!((ended.status.code(), ended.stdout), (Some(0), Vec::new()));
}

#[test]
fn what_a_program_prints_is_read_line_by_line() {
    let mut shell = Command::new("sh")
        .args(["-c", "echo one; echo two; echo three"])
        .stdout(Stdio::piped())
        .started();
    let mut printed = shell.printed();
    assert_eq!(printed.line(), "one\n");
    assert_eq!(printed.rest(), "two\nthree\n");
    // At the end of what is printed there is no line.
    assert_eq!(printed.line(), "");
    assert_eq!(shell.status().code(), Some(0));
}

#[test]
fn a_line_that_does_not_come_in_its_time_fails_the_test() {
    let mut sleeps = Command::new("sleep")
        .arg("30")
        .stdout(Stdio::piped())
        .started();
    let mut printed = sleeps.printed();
    let before = Instant::now();
    let waited = catch_unwind(AssertUnwindSafe(|| {
        printed.line_within(Duration::from_millis(300))
    }));
    let failure = waited.expect_err("the wait fails the test");
    let said = failure.downcast_ref::<String>().expect("a message");
    assert_eq!(said, "the program has printed no line within 300ms");
    assert!(before.elapsed() < Duration::from_secs(10));
}

#[test]
fn nothing_reads_what_a_program_prints_once_the_test_lets_go_of_the_reading() {
    use std::os::unix::process::ExitStatusExt;
    // The shell prints a line, waits for one, and prints again. The pipe is the
    // test's own, which keeps the end that is written into: a program that another
    // test starts holds the end that is read from for a moment still, and the
    // shell prints once that moment has passed.
    let (reads, writes) = std::io::pipe().expect("a pipe");
    let mut shell = Command::new("sh")
        .args(["-c", "echo one; read go; echo two; echo three"])
        .stdin(Stdio::piped())
        .stdout(writes.try_clone().expect("the end a second time"))
        .started();
    let mut printed = Printed::of(reads);
    assert_eq!(printed.line(), "one\n");
    drop(printed);
    assert!(nothing_reads(&writes));
    let mut asked = shell.stdin.take().expect("a pipe for what it reads");
    asked.write_all(b"go\n").expect("the shell reads it");
    // It is ended as a program is that prints for nobody.
    assert_eq!(shell.status().signal(), Some(libc::SIGPIPE));
}

#[test]
fn a_program_that_writes_where_nothing_reads_is_ended_as_one_that_prints_for_nobody() {
    use std::os::unix::process::ExitStatusExt;
    let mut shell = Command::new("sh")
        .args(["-c", "echo one"])
        .stdout(unread())
        .started();
    assert_eq!(shell.status().signal(), Some(libc::SIGPIPE));
}

#[test]
fn a_test_that_fails_for_a_program_which_still_runs_says_what_it_adds() {
    let sleeps = Command::new("sleep").arg("30").started();
    let waited = catch_unwind(AssertUnwindSafe(|| {
        sleeps.ended_within_or(Duration::from_millis(300), || "; and more".to_owned())
    }));
    let failure = waited.expect_err("the wait fails the test");
    let said = failure.downcast_ref::<String>().expect("a message");
    assert_eq!(
        said,
        "the program has not ended within 300ms; it wrote \"\" and \"\"; and more"
    );
}

#[test]
fn a_program_that_does_not_end_in_its_time_fails_the_test_and_is_ended() {
    let sleeps = Command::new("sleep").arg("30").started();
    let pid = sleeps.id();
    let before = Instant::now();
    let waited = catch_unwind(AssertUnwindSafe(|| {
        sleeps.ended_within(Duration::from_millis(300))
    }));
    let failure = waited.expect_err("the wait fails the test");
    let said = failure.downcast_ref::<String>().expect("a message");
    assert!(
        said.starts_with("the program has not ended within 300ms"),
        "{said}"
    );
    assert!(!is_a_process(pid));
    assert!(before.elapsed() < Duration::from_secs(10));
}

#[test]
fn a_pipe_that_is_held_after_the_end_of_a_program_fails_the_test() {
    // The shell ends at once, and what it started holds the pipe for a while.
    let shell = Command::new("sh")
        .args(["-c", "sleep 6 & echo begun"])
        .stdout(Stdio::piped())
        .started();
    let before = Instant::now();
    let waited = catch_unwind(AssertUnwindSafe(|| {
        shell.ended_within(Duration::from_secs(2))
    }));
    let failure = waited.expect_err("the wait fails the test");
    let said = failure.downcast_ref::<String>().expect("a message");
    assert!(
        said.starts_with("the program has ended, and something still holds a pipe"),
        "{said}"
    );
    assert!(said.contains("begun"), "{said}");
    assert!(before.elapsed() < Duration::from_secs(5));
}

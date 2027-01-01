//! A run that is recorded, and done again from its recording: by the script that was run,
//! and by one that was changed since (RFC 0018, "A recording and its replay").

mod common;
#[path = "replay/drawn.rs"]
mod drawn;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use common::{Starts, command};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let at = common::temp_dir().join(format!("cotl-replay-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&at);
        fs::create_dir(&at).expect("a folder of its own");
        Self(at)
    }

    fn file(&self, name: &str, text: &str) {
        fs::write(self.0.join(name), text).expect("a file");
    }

    /// Writes a script whose `main` has these steps.
    fn steps(&self, name: &str, steps: &str) {
        self.file(name, &format!("action main() {{\n{steps}\n}}\n"));
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.0.join(name)).expect("a text")
    }

    fn cotl(&self, words: &[&str]) -> Command {
        let mut cotl = command(env!("CARGO_BIN_EXE_cotl"));
        cotl.args(words)
            .current_dir(&self.0)
            .env("WHO", "Ada")
            .stdin(Stdio::null());
        cotl
    }

    fn records(&self, script: &str) -> Said {
        Said::of(&self.cotl(&["run", "--record", "rec", script]).ended())
    }

    fn replays(&self, script: &str) -> Said {
        Said::of(&self.cotl(&["run", "--replay", "rec", script]).ended())
    }

    /// Waits until a file is there.
    fn comes(&self, name: &str) {
        let began = Instant::now();
        while !self.0.join(name).exists() {
            assert!(began.elapsed() < common::WITHIN, "{name}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Records a script with these steps, and then replays one with others.
    fn changed(&self, before: &str, after: &str) -> Said {
        self.steps("before.cotl", before);
        self.records("before.cotl");
        self.steps("after.cotl", after);
        self.replays("after.cotl")
    }

    /// Records a script with these steps, and replays it: it says the same.
    fn same(&self, steps: &str) -> Said {
        self.steps("same.cotl", steps);
        let then = self.records("same.cotl");
        assert_eq!(
            self.replays("same.cotl"),
            then,
            "{steps}\n{}",
            self.read("rec")
        );
        then
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Sends a signal to a run.
fn signals(run: &common::Running, signal: i32) {
    let pid = i32::try_from(run.id()).expect("a number of a process");
    // SAFETY: the program is a child of this test, which it has not waited for.
    assert_eq!(unsafe { libc::kill(pid, signal) }, 0);
}

/// The status of a run, and what it wrote on its two outputs.
#[derive(Debug, PartialEq, Eq)]
struct Said(i32, String, String);

impl Said {
    fn of(ended: &Output) -> Self {
        let text = |bytes: &[u8]| String::from_utf8(bytes.to_vec()).expect("text");
        Self(
            ended.status.code().expect("a status"),
            text(&ended.stdout),
            text(&ended.stderr),
        )
    }
}

fn said(status: i32, out: &str, errors: &str) -> Said {
    Said(status, out.to_owned(), errors.to_owned())
}

const ASKS_MUCH: &str = r#"  let who = env("WHO") ?? "nobody"
  out.print f"{who} {file.exists("a")} {script.cwd} {kind(clock.now)}"
  proc.run ["sh", "-c", "exit 3"] as p else {
    out.error f"it ended with {failed.result.exit_status}"
  }
  proc.read ["cat"] input="1\n2\n3\n" as read
  for line in split(read, "\n") {
    out.print f"{int(line) * 2} {text(3.0)}"
  }
  file.write "a" text="one\ntwo\n"
  for line in file.lines("a") {
    out.print f"{line} {file.stat("a").modified.year > 2000}"
  }
  wait 30ms
  proc.start ["sh", "-c", "sleep 0.05; touch b"] as started
  wait until file.exists("b") up to 1m
  proc.wait started as ended
  out.print ended.exit_status
  proc.run ["sh", "-c", "sleep 0.$1; exit $1", "sh", text(n)] each n in [3, 1, 2] parallel 3"#;

#[test]
fn an_unchanged_script_says_again_what_it_said() {
    let folder = Folder::new("same");
    folder.steps("a.cotl", ASKS_MUCH);
    let then = folder.records("a.cotl");
    assert_eq!(then.0, 3, "{then:?}");
    assert!(then.1.contains("6 3.0\none true\ntwo true\n"), "{then:?}");
    assert_eq!(
        then.2,
        "it ended with 3\na.cotl:20: exit: sh ended with status 3\n"
    );

    // In another folder and without the variable, by another name, and with no program
    // that could be started: nothing of the machine is looked at.
    let other = Folder::new("same-elsewhere");
    other.file("rec", &folder.read("rec"));
    other.file("a.cotl", &folder.read("a.cotl"));
    let mut again = other.cotl(&["run", "--replay", "rec", "a.cotl"]);
    let began = Instant::now();
    let again = Said::of(&again.env_clear().ended());
    assert_eq!(again, then);
    assert!(began.elapsed() < Duration::from_secs(20));
    assert_eq!(fs::read_dir(&other.0).expect("a folder").count(), 2);
}

#[test]
fn each_line_of_a_recording_is_an_object_with_what_the_document_says() {
    let folder = Folder::new("lines");
    folder.file("rec", "{}");
    let old = folder.0.join("rec");
    fs::set_permissions(&old, fs::Permissions::from_mode(0o644)).expect("a mode");
    folder.steps(
        "a.cotl",
        "  proc.run [\"sh\", \"-c\", \"kill -9 $$\"] else pass\n  \
         out.print {\"$time\": 1, b: 5s} else pass\n  wait 1ms\n  script.fail \"no\" status=7",
    );
    assert_eq!(
        folder.records("a.cotl"),
        said(7, "", "a.cotl:5: failed: no\n")
    );
    let mode = fs::metadata(&old).expect("a file").permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    // The mask of the person changes nothing either, not even one that takes all away.
    folder.steps("prints.cotl", "  out.print 1");
    for mask in ["000", "777"] {
        let line = format!(
            "umask {mask}; exec {} run --record masked prints.cotl",
            env!("CARGO_BIN_EXE_cotl")
        );
        let mut masked = command("sh");
        masked.args(["-c", &line]).current_dir(&folder.0);
        assert_eq!(Said::of(&masked.ended()), said(0, "1\n", ""));
        let about = fs::metadata(folder.0.join("masked")).expect("a file");
        assert_eq!(about.permissions().mode() & 0o777, 0o600, "{mask}");
    }
    let recording = folder.read("rec");
    let mut lines = recording.lines();
    let head = lines.next().expect("a head");
    assert!(
        head.starts_with("{\"recording\": 1, \"cotl\": \""),
        "{head}"
    );
    for part in [
        "\"files\": [{\"role\": \"named\", \"sha256\": \"",
        "\"entry\": \"main\", \"arguments\": {}, \"script\": {\"script.path\": \"",
        "\"began\": {\"$time\": \"2",
    ] {
        assert!(head.contains(part), "{part}\n{head}");
    }
    let rest: Vec<&str> = lines.collect();
    assert_eq!(
        rest,
        [
            "{\"call\": 0, \"action\": \"proc.run\", \"arguments\": {\"command\": [\"sh\", \"-c\", \"kill -9 $$\"]}, \"at\": \"a.cotl:2\"}",
            "{\"answer\": 0, \"waited\": true, \"fails\": {\"code\": \"signal\", \"message\": \"sh was ended by the signal KILL\", \"result\": {\"signal\": \"KILL\"}, \"final\": false}}",
            "{\"call\": 1, \"action\": \"out.print\", \"arguments\": {\"text\": {\"$record\": [[\"$time\", 1], [\"b\", {\"$duration\": \"5s\"}]]}}, \"at\": \"a.cotl:3\"}",
            "{\"answer\": 1, \"fails\": {\"code\": \"wrong_kind\", \"message\": \"a record is not written as text: `json.text` writes it, and `??` or `or` gives a text in the place of `none`\", \"result\": null, \"final\": false}}",
            "{\"wait\": 2, \"time\": {\"$duration\": \"1ms\"}}",
            "{\"answer\": 2, \"waited\": true, \"passed\": true}",
            "{\"call\": 3, \"action\": \"script.fail\", \"arguments\": {\"message\": \"no\", \"status\": 7}, \"at\": \"a.cotl:5\"}",
            "{\"answer\": 3, \"fails\": {\"code\": \"failed\", \"message\": \"no\", \"result\": {\"exit_status\": 7}, \"final\": true}}",
            "{\"end\": \"failed\", \"status\": 7}",
        ],
        "{recording}"
    );
}

#[test]
fn what_cannot_be_recorded_or_replayed_does_nothing() {
    let folder = Folder::new("refused");
    folder.steps("a.cotl", "  file.write \"done\" text=\"\"");
    folder.file("b", "");
    std::os::unix::fs::symlink("b", folder.0.join("link")).expect("a link");
    folder.file("none", "{\"recording\": 2, \"cotl\": \"9\"}\n");
    let words: [(&[&str], &str); 15] = [
        (
            &["--record", "link", "a.cotl"],
            "link: a recording takes the place of a file, and this is none",
        ),
        (
            &["--record", ".", "a.cotl"],
            ".: a recording takes the place of a file, and this is none",
        ),
        (
            &["--record", "/dev/null", "a.cotl"],
            "/dev/null: a recording takes the place of a file, and this is none",
        ),
        (
            &["--record", "no/rec", "a.cotl"],
            "no/rec: No such file or directory (os error 2)",
        ),
        (
            &["--replay", "no", "a.cotl"],
            "no: No such file or directory (os error 2)",
        ),
        (
            &["--replay", "b", "a.cotl"],
            "b: this is no recording of a run",
        ),
        (
            &["--replay", "a.cotl", "a.cotl"],
            "a.cotl: this is no recording of a run",
        ),
        (
            &["--replay", ".", "a.cotl"],
            ".: a recording is a file, and this is none",
        ),
        (
            &["--replay", "none", "a.cotl"],
            "none: the recording has the format 2, and this `cotl` reads the format 1",
        ),
        (
            &["--replay", "b", "a.cotl", "main"],
            "the entry and its arguments are those of the recording: no word stands behind the file",
        ),
        (
            &["--replay", "b", "--record", "c", "a.cotl"],
            "--record and --replay do not go together",
        ),
        (
            &["--dry-run", "--record", "c", "a.cotl"],
            "--dry-run and --record do not go together",
        ),
        (
            &["--dry-run", "--replay", "b", "a.cotl"],
            "--dry-run and --replay do not go together",
        ),
        (
            &["--parallel", "threads", "--record", "c", "a.cotl"],
            "the uses of a run with --record take turns",
        ),
        (
            &["--parallel", "turns", "--replay", "b", "a.cotl"],
            "--parallel says how uses are done, and --replay does none",
        ),
    ];
    for (words, why) in words {
        let all: Vec<&str> = ["run"].iter().chain(words).copied().collect();
        let ended = Said::of(&folder.cotl(&all).ended());
        let first = ended.2.lines().next().unwrap_or("");
        assert_eq!(
            (ended.0, first),
            (2, format!("cotl run: {why}").as_str()),
            "{words:?}"
        );
        assert!(!folder.0.join("done").exists(), "{words:?}");
    }
    assert_eq!(folder.read("b"), "");
    let ended = folder
        .cotl(&["run", "--parallel", "turns", "--record", "c", "a.cotl"])
        .ended();
    assert_eq!(ended.status.code(), Some(0));
}

/// Each row: what the script did when it was recorded, what it does now, and what the
/// replay says.
#[test]
fn a_changed_script_is_held_to_the_order_of_its_calls() {
    let folder = Folder::new("changed");
    folder.file("a", "1\n2\n3\n");
    folder.file("b", "4\n");
    for (before, after, wants) in [
        // Another call, one that is left out, and two in another order.
        (
            "  proc.run [\"true\"]",
            "  let a = 1\n  proc.run [\"false\"]",
            said(
                2,
                "",
                "after.cotl:3: not_recorded: the script calls proc.run [\"false\"], and the recording has proc.run [\"true\"] here (before.cotl:2)\n",
            ),
        ),
        (
            "  proc.run [\"true\"]\n  proc.run [\"false\"]",
            "  proc.run [\"false\"]",
            said(
                2,
                "",
                "after.cotl:2: not_recorded: the script calls proc.run [\"false\"], and the recording has proc.run [\"true\"] here (before.cotl:2)\n",
            ),
        ),
        // No step of the script takes that it stops, and none that was put off is done.
        (
            "  proc.run [\"true\"]",
            "  defer { out.print \"put off\" }\n  proc.run [\"false\"] retry 3 wait 1s else { out.print \"taken\" }",
            said(
                2,
                "",
                "after.cotl:3: not_recorded: the script calls proc.run [\"false\"], and the recording has proc.run [\"true\"] here (before.cotl:2)\n",
            ),
        ),
        // The same call at another place, with other steps after it.
        (
            "  proc.run [\"false\"]",
            "\n\n  proc.run [\"false\"] else { out.print f\"it ended with {failed.result.exit_status}\" }",
            said(0, "it ended with 1\n", ""),
        ),
        // A `concurrent` that lets more be done at a time.
        (
            "  proc.run [\"sleep\", text(n)] each n in [0, 0, 0] parallel 2",
            "  proc.run [\"sleep\", text(n)] each n in [0, 0, 0] parallel 3",
            said(
                2,
                "",
                "after.cotl:2: not_recorded: the script calls proc.run [\"sleep\", \"0\"], and the recording has the answer of proc.run [\"sleep\", \"0\"] here\n",
            ),
        ),
        // Prints are the script's own, wherever they stand.
        (
            "  out.print \"a\"\n  let one = file.read(\"a\")\n  out.print \"b\"\n  proc.run [\"true\"]\n  out.error \"c\"",
            "  let one = file.read(\"a\")\n  out.print one end=\"\"\n  out.print file.read(\"a\") == one\n  proc.run [\"true\"]\n  script.fail \"mine\" status=9",
            said(9, "1\n2\n3\ntrue\n", "after.cotl:6: failed: mine\n"),
        ),
        // A fact that nothing read, one that a call may have changed, and those that no
        // step changes.
        (
            "  proc.run [\"true\"]",
            "  out.print env(\"WHO\") ?? \"none\"\n  proc.run [\"true\"]",
            said(
                2,
                "",
                "after.cotl:2: not_recorded: the script reads env(\"WHO\"), and the recording does not have it\n",
            ),
        ),
        (
            "  proc.run [\"true\"]\n  out.print env(\"WHO\") ?? \"none\"",
            "  out.print env(\"WHO\") ?? \"none\"\n  out.print script.tool == script.tool and script.os != \"\"\n  proc.run [\"true\"]",
            said(0, "Ada\ntrue\n", ""),
        ),
        (
            "  proc.run [\"true\"]\n  out.print \"WHO\" in env.names",
            "  out.print \"WHO\" in env.names\n  proc.run [\"true\"]\n  out.print len(env.names) > 0",
            said(0, "true\ntrue\n", ""),
        ),
        (
            "  let a = file.read(\"a\")\n  proc.run [\"true\"]",
            "  proc.run [\"true\"]\n  let a = file.read(\"a\")",
            said(
                2,
                "",
                "after.cotl:3: not_recorded: the script reads file.read(\"a\"), and the recording has it before proc.run [\"true\"] (before.cotl:3)\n",
            ),
        ),
        (
            "  proc.run [\"true\"]\n  let a = file.read(\"a\")",
            "  let a = file.read(\"a\")\n  proc.run [\"true\"]",
            said(
                2,
                "",
                "after.cotl:2: not_recorded: the script reads file.read(\"a\"), and the recording has it after proc.run [\"true\"] (before.cotl:2)\n",
            ),
        ),
        // What was read before a call is given no more behind it, and what was read behind
        // a wait that the script has as well is not given beside that wait.
        (
            "  let a = file.read(\"a\")\n  proc.run [\"true\"]",
            "  let a = file.read(\"a\")\n  out.print a == file.read(\"a\")\n  proc.run [\"true\"]\n  let b = file.read(\"a\")",
            said(
                2,
                "true\n",
                "after.cotl:5: not_recorded: the script reads file.read(\"a\"), and the recording has it before proc.run [\"true\"] (before.cotl:3)\n",
            ),
        ),
        (
            "  let b = file.read(\"b\")\n  wait 10ms\n  let a = file.read(\"a\")\n  proc.run [\"true\"]",
            "  let b = file.read(\"b\")\n  _use n each n in [1, 2] parallel 2\n  proc.run [\"true\"]\n}\n\naction _use(n: int) {\n  if n == 1 { wait 10ms } else { out.print file.read(\"a\") }",
            said(
                2,
                "",
                "after.cotl:8: not_recorded: the script reads file.read(\"a\"), and the recording has it before proc.run [\"true\"] (before.cotl:5)\n",
            ),
        ),
        // More readings of one fact between two calls are given the last, but for the
        // clock's.
        (
            "  let a = clock.now\n  proc.run [\"true\"]",
            "  let a = clock.now\n  let b = clock.now\n  proc.run [\"true\"]",
            said(
                2,
                "",
                "after.cotl:3: not_recorded: the script reads clock.now, and the recording has it before proc.run [\"true\"] (before.cotl:3)\n",
            ),
        ),
        // A stream of another file, one that is ended sooner, one that is asked for more.
        (
            "  for line in file.lines(\"a\") { out.print line }",
            "  for line in file.lines(\"b\") { out.print line }",
            said(
                2,
                "",
                "after.cotl:2: not_recorded: the script goes through file.lines(\"b\"), and the recording has a `for` over file.lines(\"a\") here\n",
            ),
        ),
        (
            "  for line in file.lines(\"a\") { out.print line }\n  proc.run [\"true\"]",
            "  for line in file.lines(\"a\") {\n    out.print line\n    if line == \"2\" { break }\n  }\n  proc.run [\"true\"]\n  out.print \"end\"",
            said(0, "1\n2\nend\n", ""),
        ),
        (
            "  for line in file.lines(\"a\") { break }\n  proc.run [\"true\"]",
            "  for line in file.lines(\"a\") { out.print line }\n  proc.run [\"true\"]",
            said(
                2,
                "1\n",
                "after.cotl:2: not_recorded: the script takes the next element of a `for`, and the recording has proc.run [\"true\"] here (before.cotl:3)\n",
            ),
        ),
        // What the script did not come to.
        (
            "  proc.run [\"true\"]\n  proc.run [\"true\"]\n  out.print \"x\"\n  proc.run [\"echo\", \"3\"] output=\"drop\"",
            "  proc.run [\"true\"]\n  out.print \"done\"",
            said(
                0,
                "done\n",
                "after.cotl: the recording has 2 calls that the script did not make, the first of them: proc.run [\"true\"] (before.cotl:3)\n",
            ),
        ),
        // Waits of the same time pass where they passed, and others at once.
        (
            "  wait 20ms\n  proc.run [\"true\"]\n  wait 1ms",
            "  wait 1h\n  wait 20ms\n  wait 2h\n  proc.run [\"true\"]\n  out.print \"done\"",
            said(0, "done\n", ""),
        ),
    ] {
        assert_eq!(
            folder.changed(before, after),
            wants,
            "{before}\n---\n{after}\n{}",
            folder.read("rec")
        );
    }
}

#[test]
fn a_wait_until_of_a_changed_script_looks_as_often_as_it_looked() {
    let folder = Folder::new("until");
    let begins = "  proc.start [\"sh\", \"-c\", \"sleep 0.2; touch there\"] as p\n";
    let before = format!("{begins}  wait until file.exists(\"there\") up to 1m\n  proc.wait p");
    // The limit of now says nothing: that wait came to its end.
    for limit in ["1ms", "1h"] {
        let after = format!(
            "{begins}  out.print \"waits\"\n  wait until file.exists(\"there\") up to {limit}\n  out.print \"is there\"\n  proc.wait p"
        );
        let _ = fs::remove_file(folder.0.join("there"));
        assert_eq!(
            folder.changed(&before, &after),
            said(0, "waits\nis there\n", "")
        );
    }
    let looks = folder.read("rec").matches("\"look\": true").count();
    assert!(looks > 1, "{}", folder.read("rec"));
    // One that wants more than the recording has.
    let after =
        format!("{begins}  wait until file.exists(\"there\") and false up to 1h\n  proc.wait p");
    let _ = fs::remove_file(folder.0.join("there"));
    let ended = folder.changed(&before, &after);
    assert_eq!((ended.0, ended.1.as_str()), (2, ""), "{ended:?}");
    assert!(ended.2.starts_with("after.cotl:3: not_recorded: the script waits for the answer of a `wait until`, and the recording has "), "{ended:?}");
    // And one that came to its limit, which comes to it again.
    assert_eq!(
        folder.changed(
            "  wait until file.exists(\"nowhere\") up to 50ms",
            "  out.print 1\n  wait until file.exists(\"nowhere\") up to 1h",
        ),
        said(
            1,
            "1\n",
            "after.cotl:3: timeout: the value of `wait until` did not hold within its limit\n"
        )
    );
}

#[test]
fn nothing_is_done_outside_by_a_replay() {
    let folder = Folder::new("outside");
    folder.steps(
        "a.cotl",
        "  file.temp as t\n  out.print t\n  file.write t text=\"mine\"\n  proc.start [\"sleep\", \"9\"] as p\n  \
         proc.stop p\n  file.write \"made\" text=\"x\"\n  file.remove \"made\"",
    );
    let then = folder.records("a.cotl");
    assert_eq!((then.0, then.2.as_str()), (0, ""), "{then:?}");
    let temp = PathBuf::from(then.1.trim_end());
    assert!(!temp.exists());
    fs::write(&temp, "another's").expect("a file");
    folder.file("made", "kept");
    assert_eq!(folder.replays("a.cotl"), then);
    assert_eq!(fs::read_to_string(&temp).expect("a text"), "another's");
    assert_eq!(folder.read("made"), "kept");
    fs::remove_file(&temp).expect("the file of the test");
}

#[test]
fn a_run_that_a_signal_ended_is_ended_by_it_again() {
    let folder = Folder::new("signal");
    for (steps, wants) in [
        (
            "  let a = [0]\n  while true { set a = [a[0] + 1] }",
            said(130, "", ""),
        ),
        (
            "  defer { out.print \"put off\" }\n  proc.run [\"sleep\", \"20\"]",
            said(130, "put off\n", ""),
        ),
        (
            "  defer { proc.read [\"echo\", \"x\"] as x\n out.print x }\n  wait 1h",
            said(130, "x\n", ""),
        ),
        (
            "  defer { while true { } }\n  while true { }",
            said(130, "", ""),
        ),
        // A second signal lets the run go where it stands.
        (
            "  defer { proc.run [\"sleep\", \"21\"] }\n  defer { out.print \"first\" }\n  wait 1h",
            said(130, "first\n", ""),
        ),
    ] {
        folder.steps(
            "a.cotl",
            &format!("  file.write \"goes\" text=\"\"\n{steps}"),
        );
        let _ = fs::remove_file(folder.0.join("goes"));
        let mut run = folder.cotl(&["run", "--record", "rec", "a.cotl"]);
        let run = run.stdout(Stdio::piped()).stderr(Stdio::piped()).started();
        folder.comes("goes");
        std::thread::sleep(Duration::from_millis(150));
        signals(&run, libc::SIGINT);
        if steps.contains("defer { while") || steps.contains("defer { proc.run") {
            std::thread::sleep(Duration::from_millis(150));
            signals(&run, libc::SIGINT);
        }
        assert_eq!(Said::of(&run.ended()), wants, "{steps}");
        assert_eq!(
            folder.replays("a.cotl"),
            wants,
            "{steps}\n{}",
            folder.read("rec")
        );
        // And the script is ended where it was changed: a computation that does not end
        // by itself is ended a little later.
        let changed = folder
            .read("a.cotl")
            .replace("  file.write", "  out.print 1\n  file.write");
        folder.file("b.cotl", &changed);
        let Said(status, out, errors) = wants;
        assert_eq!(
            folder.replays("b.cotl"),
            Said(status, format!("1\n{out}"), errors),
            "{steps}\n{}",
            folder.read("rec")
        );
    }
}

#[test]
fn a_recording_that_was_cut_is_replayed_as_far_as_it_goes() {
    let folder = Folder::new("cut");
    folder.steps(
        "a.cotl",
        "  out.print 1\n  proc.run [\"true\"]\n  out.print 2\n  proc.run [\"true\"]",
    );
    folder.records("a.cotl");
    let whole = folder.read("rec");
    let lines: Vec<&str> = whole.split_inclusive('\n').collect();
    for cut in 1..lines.len() {
        let mut text = lines[..cut].concat();
        text.push_str("{\"half\": ");
        folder.file("rec", &text);
        let ended = folder.replays("a.cotl");
        assert_eq!(ended.0, 2, "{ended:?}");
        assert!(
            ended.2.contains(": not_recorded: ")
                && ended.2.ends_with(", and the recording was cut here\n"),
            "{ended:?}"
        );
        assert!("1\n2\n".starts_with(&ended.1), "{ended:?}");
    }
    // One that someone changed.
    folder.file("rec", &whole.replace("\"true\"", "\"false\""));
    assert_eq!(
        folder.replays("a.cotl"),
        said(
            2,
            "1\n",
            "a.cotl:3: replay_differs: the script calls proc.run [\"true\"], and the recording has proc.run [\"false\"] here (a.cotl:3)\n"
        )
    );
    folder.file(
        "rec",
        &whole.replace("{\"answer\": 1, ", "{\"antwort\": 1, "),
    );
    let ended = folder.replays("a.cotl");
    assert!(
        ended.2.contains("line 5 of the recording is none"),
        "{ended:?}"
    );
}

/// The text stands ten times in the argument, once in memory: a line for it would take
/// 300 MiB.
#[test]
fn a_recording_ends_where_a_line_would_be_too_long_and_the_run_goes_on() {
    let folder = Folder::new("long");
    folder.file("big", &"a".repeat(30 << 20));
    folder.steps(
        "a.cotl",
        "  out.print 1\n  let t = file.read(\"big\")\n  proc.run [\"true\"]\n  out.print [t, t, t, t, t, t, t, t, t, t] else pass\n  proc.run [\"false\"] else pass\n  out.print 2\n  script.fail \"no\"",
    );
    let ends = "rec: limit: the recording ends here: a line of a recording takes 256 MiB at most, and this one takes more\n";
    let fails = "a.cotl:8: failed: no\n";
    let ended = folder.records("a.cotl");
    assert_eq!(ended, said(1, "1\n2\n", &format!("{ends}{fails}")));
    // The call before the long one is there with its answer, and nothing behind it.
    let text = folder.read("rec");
    let last: Vec<&str> = text.lines().rev().take(2).collect();
    assert_eq!(
        last,
        [
            "{\"answer\": 1, \"waited\": true, \"gives\": {\"exit_status\": 0}}",
            "{\"call\": 1, \"action\": \"proc.run\", \"arguments\": {\"command\": [\"true\"]}, \"at\": \"a.cotl:4\"}"
        ]
    );
    assert!(text.ends_with('\n'));
    let ended = folder.replays("a.cotl");
    assert_eq!((ended.0, &*ended.1), (2, "1\n"));
    assert!(
        ended.2.starts_with("a.cotl:5: not_recorded: ")
            && ended.2.ends_with(", and the recording was cut here\n"),
        "{}",
        ended.2
    );
}

/// A file from somebody else: a line without an end is not read into memory.
#[test]
fn a_line_that_is_too_long_ends_a_replay() {
    let folder = Folder::new("endless");
    folder.steps("a.cotl", "  out.print 1\n  proc.run [\"true\"]");
    folder.records("a.cotl");
    let head = folder.read("rec").lines().next().expect("a line").len() as u64 + 1;
    let long = 257 << 20;
    // What is not written of a file takes no room on the disk, and is read as zeros.
    let file = fs::OpenOptions::new()
        .write(true)
        .open(folder.0.join("rec"))
        .expect("the recording");
    file.set_len(head).expect("its first line");
    file.set_len(head + long).expect("a long line");
    assert_eq!(
        folder.replays("a.cotl"),
        said(
            2,
            "",
            "a.cotl:2: not_recorded: the script calls out.print 1, and line 2 of the recording takes more than 256 MiB\n"
        )
    );
    file.set_len(0).expect("an empty file");
    file.set_len(long).expect("a long line");
    assert_eq!(
        folder.replays("a.cotl"),
        said(
            2,
            "",
            "cotl run: rec: a line of a recording takes 256 MiB at most, and this one takes more\n"
        )
    );
}

/// What the tool says of a recording has no sign in it that a terminal obeys.
#[test]
fn a_message_shows_the_control_characters_of_a_recording() {
    let folder = Folder::new("signs");
    folder.steps("a.cotl", "  let a = env(\"WHO\")\n  proc.run [\"true\"]");
    folder.records("a.cotl");
    let whole = folder.read("rec");
    for (from, to) in [
        ("\"entry\": \"main\"", "\"entry\": \"m!\""),
        ("\"arguments\": {}", "\"arguments\": {\"a!\": 1}"),
        (
            "\"files\": [",
            "\"files\": [{\"role\": \"place\", \"path\": \"p!\", \"sha256\": \"0\"}, ",
        ),
        ("\"fact\": \"env\"", "\"fact\": \"e!\""),
        ("\"action\": \"proc.run\"", "\"action\": \"p!\""),
        ("{\"command\": [", "{\"c!\": ["),
        ("\"at\": \"a.cotl:3\"", "\"at\": \"a!\", \"b\": 1"),
        ("\"end\": \"done\"", "\"end\": \"d!\""),
    ] {
        assert!(whole.contains(from), "{from}: {whole}");
        let mut text = whole.replacen(from, &to.replace('!', "\\u001b[31m\\u009b"), 1);
        if to.contains("a!\", \"b") {
            text = text.replace("[\"true\"]", "[\"no\"]");
        }
        folder.file("rec", &text);
        let ended = folder.replays("a.cotl");
        assert_eq!(ended.0, 2, "{to}: {ended:?}");
        assert!(ended.2.contains("\\u{1b}[31m\\u{9b}"), "{to}: {ended:?}");
        assert!(
            !ended.2.trim_end().contains(char::is_control),
            "{to}: {ended:?}"
        );
    }
}

#[test]
fn the_arguments_of_a_recording_go_to_the_parameters_of_their_names() {
    let folder = Folder::new("arguments");
    folder.file("a.cotl", "action main(who: text, n: int = 2, d: duration = 1s) {\n  out.print f\"{who} {n} {d}\"\n}\n");
    let ended = folder
        .cotl(&["run", "--record", "rec", "a.cotl", "Ada", "-d", "90s"])
        .ended();
    assert_eq!(Said::of(&ended), said(0, "Ada 2 90s\n", ""));
    assert_eq!(folder.replays("a.cotl"), said(0, "Ada 2 90s\n", ""));
    for (head, wants) in [
        (
            "d: duration, n: int = 5, who: text",
            said(0, "Ada 5 90s\n", ""),
        ),
        (
            "who: text, n: int = 1, d: text = \"\"",
            said(
                2,
                "",
                "cotl run: rec: the run was given `d` as a duration, and `main` takes text there\n",
            ),
        ),
        (
            "who: text, n: int = 1",
            said(
                2,
                "",
                "cotl run: rec: the run was given `d`, and `main` has no such parameter\n",
            ),
        ),
        (
            "who: text, n: int, d: duration",
            said(
                2,
                "",
                "cotl run: rec: `main` takes `n`, which the run was not given\n",
            ),
        ),
    ] {
        let d = if head.contains("d:") { "{d}" } else { "" };
        folder.file(
            "b.cotl",
            &format!("action main({head}) {{\n  out.print f\"{{who}} {{n}} {d}\"\n}}\n"),
        );
        assert_eq!(folder.replays("b.cotl"), wants, "{head}");
    }
    folder.file("b.cotl", "action other() { }\n");
    assert_eq!(
        folder.replays("b.cotl"),
        said(
            2,
            "",
            "cotl run: rec: the run began with the action `main`, which the script does not have\n"
        )
    );
}

#[test]
fn a_file_that_a_script_uses_is_one_of_its_recording() {
    let folder = Folder::new("uses");
    fs::create_dir(folder.0.join("lib")).expect("a folder");
    folder.file(
        "lib/one.cotl",
        "action says(what: text) {\n  proc.read [\"echo\", what] as x\n  out.print x\n}\n",
    );
    folder.file(
        "a.cotl",
        "use \"lib/one.cotl\" as one\naction main() { one.says \"hello\" }\n",
    );
    assert_eq!(folder.records("a.cotl"), said(0, "hello\n", ""));
    let recording = folder.read("rec");
    assert!(
        recording.contains("{\"role\": \"used\", \"path\": \"lib/one.cotl\", \"sha256\": \""),
        "{recording}"
    );
    assert!(recording.contains("/lib/one.cotl:2\"}"), "{recording}");
    assert_eq!(folder.replays("a.cotl"), said(0, "hello\n", ""));
    // Where it was changed, the script is one that was changed.
    folder.file(
        "lib/one.cotl",
        "action says(what: text) {\n  proc.read [\"echo\", what + \"!\"] as x\n  out.print x\n}\n",
    );
    // A file that is used is named by its whole path, here as in the line of a failure.
    let ended = folder.replays("a.cotl").2;
    assert_eq!(
        ended.replace(&format!("{}/", folder.0.display()), ""),
        "lib/one.cotl:2: not_recorded: the script calls proc.read [\"echo\", \"hello!\"], and the recording has proc.read [\"echo\", \"hello\"] here (lib/one.cotl:2)\n"
    );
    folder.file(
        "lib/one.cotl",
        "action says(what: text) {\n  proc.read [\"echo\", what] as x\n  out.print f\"<{x}>\"\n}\n",
    );
    assert_eq!(folder.replays("a.cotl"), said(0, "<hello>\n", ""));
}

#[test]
fn a_replay_with_traces_shows_each_call() {
    let folder = Folder::new("trace");
    folder.steps("a.cotl", "  proc.run [\"true\"]\n  out.print 1");
    folder.records("a.cotl");
    let traced = said(
        0,
        "1\n",
        "a.cotl:2: call: proc.run [\"true\"]\na.cotl:3: call: out.print 1\n",
    );
    let trace = |script: &str| {
        Said::of(
            &folder
                .cotl(&["run", "--trace", "--replay", "rec", script])
                .ended(),
        )
    };
    let recorded = folder
        .cotl(&["run", "--trace", "--record", "rec", "a.cotl"])
        .ended();
    assert_eq!(trace("a.cotl"), Said::of(&recorded));
    assert_eq!(Said::of(&recorded).0, traced.0);
}

#[test]
fn the_lines_of_a_program_are_given_once() {
    let folder = Folder::new("once");
    let begins = "  proc.start [\"printf\", \"1\\n2\\n3\\n\"] output=\"read\" as p\n";
    let whole = format!(
        "{begins}  for line in proc.lines(p) {{ out.print line }}\n  for line in proc.lines(p) {{ out.print line }}\n  proc.wait p"
    );
    assert_eq!(folder.same(&whole).1, "1\n2\n3\n");
    let sooner = format!(
        "{begins}  for line in proc.lines(p) {{ break }}\n  for line in proc.lines(p) {{ out.print line }}\n  proc.wait p"
    );
    let ended = folder.changed(&whole, &sooner);
    assert_eq!((ended.0, ended.1.as_str()), (2, ""), "{ended:?}");
    assert!(
        ended
            .2
            .contains("and it left lines of it before that the run had taken"),
        "{ended:?}"
    );
}

/// The same where the lines are taken in another way the second time, and where a step gives
/// what no `for` took.
#[test]
fn lines_that_a_changed_script_left_are_missed_however_they_are_taken() {
    let folder = Folder::new("once-more");
    let begins = "  proc.start [\"printf\", \"1\\n2\\n3\\n\"] output=\"read\" as p\n";
    let then = |first: &str, second: &str| {
        format!("{begins}  for line in proc.lines(p) {{ {first} }}\n  {second}")
    };
    for (second, does) in [
        (
            "for line in proc.lines(p, idle=10s, raw=true) { out.print line ?? \"\" }",
            "goes through proc.lines({pid: ",
        ),
        (
            "proc.wait p output=\"keep\" as ended\n  out.print ended.output",
            "calls proc.wait {pid: ",
        ),
        (
            "proc.stop p output=\"keep\" as ended\n  out.print ended.output",
            "calls proc.stop {pid: ",
        ),
    ] {
        let whole = then("if line == \"2\" { break }", second);
        assert!(folder.same(&whole).1.starts_with('3'), "{second}");
        let ended = folder.changed(&whole, &then("break", second));
        assert_eq!((ended.0, ended.1.as_str()), (2, ""), "{ended:?}");
        for part in [
            does,
            "and it left lines of it before that the run had taken",
        ] {
            assert!(ended.2.contains(part), "{part}: {ended:?}");
        }
    }
    // One that leaves nothing to miss goes on.
    let step = "proc.wait p output=\"keep\" as ended\n  out.print ended.output";
    let whole = then("out.print line", step);
    let ended = folder.changed(&whole, &then("out.print f\"{line}!\"", step));
    assert_eq!(
        (ended.0, ended.1.as_str()),
        (0, "1!\n2!\n3!\n\n"),
        "{ended:?}"
    );
    // And one that waits alone misses nothing of what a `for` left.
    for (step, says) in [
        (
            "proc.wait p as ended\n  out.print json.text(ended)",
            "{\"exit_status\": 0}\n",
        ),
        ("proc.stop p as ended\n  out.print len(ended)", "1\n"),
    ] {
        let whole = then("if line == \"2\" { break }", step);
        assert_eq!(folder.same(&whole).0, 0, "{step}");
        let ended = folder.changed(&whole, &then("break", step));
        assert_eq!((ended.0, ended.1.as_str()), (0, says), "{step}: {ended:?}");
    }
}

/// A recording that was made when a stream took fewer arguments names fewer of them, and is
/// replayed all the same.
#[test]
fn a_recording_from_before_an_argument_was_added_goes_again() {
    let folder = Folder::new("fewer");
    folder.file("text", "a\nb\n");
    let steps = "  for line in file.lines(\"text\") { out.print line }\n  for line in script.lines { out.print line }\n  proc.start [\"echo\", \"c\"] output=\"read\" as p\n  for line in proc.lines(p) { out.print line }\n  proc.wait p";
    folder.steps("a.cotl", steps);
    let then = folder.records("a.cotl");
    assert_eq!(then.1, "a\nb\nc\n");
    let now = folder.read("rec");
    let mut before = now.clone();
    for (with, without) in [
        (
            "\"file.lines\", \"arguments\": [\"text\", null, null]",
            "\"file.lines\", \"arguments\": [\"text\", null]",
        ),
        (
            "\"script.lines\", \"arguments\": [null, null]",
            "\"script.lines\", \"arguments\": []",
        ),
    ] {
        assert_eq!(before.matches(with).count(), 1, "{with}: {before}");
        before = before.replace(with, without);
    }
    let of_program = "}, null, null]";
    assert_eq!(before.matches(of_program).count(), 1, "{before}");
    folder.file("rec", &before.replace(of_program, "}, null]"));
    assert_eq!(folder.replays("a.cotl"), then);
    // And by a script that was changed since.
    folder.steps("b.cotl", &format!("{steps}\n  out.print \"d\""));
    let ended = folder.replays("b.cotl");
    assert_eq!(
        (ended.0, ended.1.as_str()),
        (0, "a\nb\nc\nd\n"),
        "{ended:?}"
    );
}

#[test]
fn a_run_whose_output_nobody_read_any_more_ends_so_again() {
    let folder = Folder::new("pipe");
    let steps = "  defer { out.error \"put off\" }\n  while true { out.print \"line\" }";
    folder.steps("a.cotl", steps);
    let mut run = folder.cotl(&["run", "--record", "rec", "a.cotl"]);
    let run = run
        .stdout(common::unread())
        .stderr(Stdio::piped())
        .started();
    assert_eq!(Said::of(&run.ended()), said(141, "", "put off\n"));
    // The line that nobody read is printed here, where somebody reads it.
    assert_eq!(folder.replays("a.cotl"), said(141, "line\n", "put off\n"));
    // Where nobody reads what the replay prints, that ends the replay.
    let mut again = folder.cotl(&["run", "--replay", "rec", "a.cotl"]);
    let again = again
        .stdout(common::unread())
        .stderr(Stdio::piped())
        .started();
    assert_eq!(Said::of(&again.ended()).0, 141);
    // A script that prints without an end is ended a little later.
    folder.steps("b.cotl", &steps.replace("line", "another"));
    let Said(status, out, errors) = folder.replays("b.cotl");
    assert_eq!((status, errors.as_str()), (141, "put off\n"));
    assert!(out.lines().all(|line| line == "another"));
}

#[test]
fn a_script_is_replayed_at_the_place_at_which_it_was_run() {
    let folder = Folder::new("place");
    folder.file(
        "quiet.json",
        r#"{"place": "quiet", "level": 3, "packs": ["file", "out", "script"], "only": ["file.exists", "out.*", "script.*"], "parallel": 2}"#,
    );
    fs::create_dir(folder.0.join("sub")).expect("a folder");
    folder.steps("sub/a.cotl", "  out.print file.exists(\"quiet.json\")");
    let at = |place: &[&str], how: &str| {
        let words = [&["run"], place, &[how, "rec", "sub/a.cotl"]].concat();
        Said::of(&folder.cotl(&words).ended())
    };
    let place = ["--place", "quiet.json"];
    assert_eq!(at(&place, "--record"), said(0, "true\n", ""));
    let recording = folder.read("rec");
    assert!(
        recording.contains("{\"role\": \"place\", \"path\": \"../quiet.json\", \"sha256\": \""),
        "{recording}"
    );
    assert_eq!(at(&place, "--replay"), said(0, "true\n", ""));
    assert_eq!(
        at(&[], "--replay"),
        said(
            2,
            "",
            "cotl run: rec: the run was recorded with the file of a place, `../quiet.json` from the folder of the script: `--place FILE` names it\n"
        )
    );
}

/// Of several packs the one is named that is not given, and not the last of them.
#[test]
fn a_replay_says_which_pack_is_missing() {
    let folder = Folder::new("packs");
    let pack = |name: &str| {
        format!(
            "{{\"pack\": \"{name}\", \"version\": 1, \"program\": [\"true\"], \"actions\": [{{\"name\": \
             \"{name}.go\", \"effect\": [\"starts\"], \"params\": {{\"type\": \"object\", \"properties\": \
             {{}}}}}}]}}"
        )
    };
    for name in ["one", "two", "three"] {
        folder.file(&format!("{name}.json"), &pack(name));
    }
    folder.steps("a.cotl", "  out.print 1");
    let went = |how: &str, packs: &[&str]| {
        let packs = packs.iter().flat_map(|pack| ["--pack", pack]);
        let words: Vec<&str> = ["run"].into_iter().chain(packs).collect();
        Said::of(
            &folder
                .cotl(&[&words[..], &[how, "rec", "a.cotl"]].concat())
                .ended(),
        )
    };
    let all = ["one.json", "two.json", "three.json"];
    assert_eq!(went("--record", &all), said(0, "1\n", ""));
    // In another order, and one of them under another name.
    folder.file("moved.json", &pack("two"));
    let turned = ["three.json", "moved.json", "one.json"];
    assert_eq!(went("--replay", &turned), said(0, "1\n", ""));
    for (given, missing) in [
        (&["two.json", "three.json"][..], "one.json"),
        (&["one.json", "three.json"], "two.json"),
        (&["three.json", "moved.json"], "one.json"),
        (&["two.json", "one.json"], "three.json"),
        (&[], "one.json"),
    ] {
        let why = format!(
            "cotl run: rec: the run was recorded with the file of a pack, `{missing}` from the folder of the script: `--pack FILE` names it\n"
        );
        assert_eq!(went("--replay", given), said(2, "", &why), "{given:?}");
    }
}

/// A folder of a script that is drawn, in which it is recorded: without a signal, or with
/// one after so many milliseconds, and maybe a second one. Nothing, where the signal came
/// when the run was over already and ended the tool itself.
fn recorded(folder: &Folder, draws: &mut drawn::Draws, ended: bool) -> Option<Said> {
    folder.file("a", "1\n2\n3\n");
    if !ended {
        return Some(folder.records("a.cotl"));
    }
    let mut run = folder.cotl(&["run", "--record", "rec", "a.cotl"]);
    let run = run.stdout(Stdio::piped()).stderr(Stdio::piped()).started();
    folder.comes("rec");
    let after = |draws: &mut drawn::Draws, most| {
        std::thread::sleep(Duration::from_millis(draws.below(most)));
    };
    after(draws, 80);
    let one = [libc::SIGINT, libc::SIGTERM, libc::SIGHUP][draws.below(3) as usize];
    signals(&run, one);
    if draws.chance(25) {
        after(draws, 10);
        signals(&run, libc::SIGINT);
    }
    let ended = run.ended();
    ended.status.code().map(|_| Said::of(&ended))
}

/// The lines for failures without the line of the script that they name.
fn without_places(said: Said) -> Said {
    let Said(status, out, errors) = said;
    let errors = errors.lines().map(|line| {
        let place = line.split_once(".cotl:").map(|(_, rest)| rest);
        let rest = place.map(|rest| rest.trim_start_matches(|c: char| c == ':' || c.is_numeric()));
        format!("{}\n", rest.unwrap_or(line))
    });
    Said(status, out, errors.collect())
}

/// Draws scripts, records each, and replays it as it is and with lines that print put in.
fn drawn_scripts_go_again(name: &str, seeds: std::ops::Range<u64>, ended: bool) {
    let next = std::sync::atomic::AtomicU64::new(seeds.start);
    let with_signals = std::sync::atomic::AtomicU64::new(0);
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                loop {
                    let seed = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if seed >= seeds.end {
                        return;
                    }
                    let mut draws = drawn::Draws::of(seed);
                    let folder = Folder::new(&format!("{name}-{seed}"));
                    let script = drawn::script(&mut draws);
                    folder.file("a.cotl", &script);
                    let Some(then) = recorded(&folder, &mut draws, ended) else {
                        continue;
                    };
                    assert_ne!(then.0, 2, "{seed}: {then:?}\n{script}");
                    // What the files are now is no matter.
                    let _ = fs::remove_file(folder.0.join("a"));
                    let again = folder.replays("a.cotl");
                    let recording = folder.read("rec");
                    assert_eq!(again, then, "{seed}:\n{script}\n{recording}");
                    if ended {
                        let has = recording.contains("\n{\"signal\": ");
                        with_signals.fetch_add(has.into(), std::sync::atomic::Ordering::Relaxed);
                        // Where the signal came upon steps that the order does not have, a
                        // changed script may be ended a little before or behind it.
                        continue;
                    }
                    let changed = drawn::with_prints(&mut draws, &script);
                    folder.file("b.cotl", &changed);
                    let Said(status, out, errors) = without_places(folder.replays("b.cotl"));
                    let put_in = format!("{}\n", drawn::PUT_IN);
                    let out = out.split_inclusive('\n').filter(|line| *line != put_in);
                    assert_eq!(
                        Said(status, out.collect(), errors),
                        without_places(then),
                        "{seed}:\n{changed}\n{recording}"
                    );
                }
            });
        }
    });
    // A run may be over before its signal comes. Where most were, nothing was shown.
    let with_signals = with_signals.into_inner();
    println!("{with_signals} recordings have a signal");
    assert!(!ended || with_signals >= SIGNALS, "{with_signals}");
}

/// The least number of the recordings of runs that were sent a signal that have to have it.
const SIGNALS: u64 = 20;

#[test]
fn a_script_that_is_drawn_goes_again_as_it_went() {
    drawn_scripts_go_again("drawn", 0..160, false);
}

#[test]
fn a_script_that_is_drawn_and_ended_by_a_signal_goes_again_as_it_went() {
    drawn_scripts_go_again("ended", 1000..1160, true);
}

#[test]
fn a_signal_that_came_while_a_fact_was_read_ends_the_replay_behind_that_fact() {
    let folder = Folder::new("inside");
    let made = Command::new("mkfifo").arg(folder.0.join("pipe")).status();
    assert!(made.expect("mkfifo").success());
    let writes = "proc.start [\"sh\", \"-c\", \"exec yes > pipe\"]\n  ";
    for (before, reads) in [
        // The test holds the standard input open, and writes nothing.
        ("", "let a = script.input ?? \"none\""),
        (writes, "let a = file.sha256(\"pipe\") ?? \"none\""),
        // Nothing opens the pipe at its other end.
        ("", "let a = file.read(\"pipe\") ?? \"none\""),
    ] {
        let steps = format!(
            "  defer {{ out.print \"tidied\" }}\n  file.write \"goes\" text=\"\"\n  \
             {before}{reads}\n  out.print a"
        );
        folder.steps("a.cotl", &steps);
        let _ = fs::remove_file(folder.0.join("goes"));
        let mut run = folder.cotl(&["run", "--record", "rec", "a.cotl"]);
        let mut run = run
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .started();
        let held = run.stdin.take();
        folder.comes("goes");
        std::thread::sleep(Duration::from_millis(200));
        signals(&run, libc::SIGTERM);
        let then = said(143, "tidied\n", "");
        assert_eq!(Said::of(&run.ended()), then, "{reads}");
        drop(held);
        let recording = folder.read("rec");
        assert!(recording.contains("\"computing\": true"), "{recording}");
        assert_eq!(folder.replays("a.cotl"), then, "{reads}\n{recording}");
        // A changed script comes to it as well, and one that computes there without an
        // end in place of reading is ended a little later.
        for now in [
            format!("out.print \"here\"\n  {reads}"),
            "out.print \"here\"\n  let a = 1\n  while true { }".to_owned(),
        ] {
            folder.steps("b.cotl", &steps.replace(reads, &now));
            let wants = said(143, "here\ntidied\n", "");
            assert_eq!(folder.replays("b.cotl"), wants, "{now}\n{recording}");
        }
        // Nothing was given then, so a script that reads it sooner is told so.
        let sooner = steps.replace("  file.write", &format!("  {reads}\n  file.write"));
        folder.steps("c.cotl", &sooner.replacen("let a", "let b", 1));
        let Said(status, out, errors) = folder.replays("c.cotl");
        assert_eq!((status, out.as_str()), (2, ""), "{errors}");
        assert!(
            errors.contains("not_recorded: the script reads"),
            "{errors}"
        );
    }
}

#[test]
fn the_status_says_the_signal_where_no_line_has_it() {
    // Two signals that the host found at once: it was let go at the second one, and wrote
    // no line for the first.
    let folder = Folder::new("both");
    let steps = "  defer { out.print \"tidied\" }\n  proc.run [\"sleep\", \"5\"]\n  \
                 proc.run [\"true\"]";
    folder.steps("a.cotl", steps);
    let mut run = folder.cotl(&["run", "--record", "rec", "a.cotl"]);
    let run = run.stdout(Stdio::piped()).stderr(Stdio::piped()).started();
    folder.comes("rec");
    std::thread::sleep(Duration::from_millis(200));
    signals(&run, libc::SIGHUP);
    run.ended();
    let recording = folder.read("rec");
    let call = recording.lines().take(2).collect::<Vec<_>>().join("\n");
    let end = "{\"end\": \"signal\", \"status\": 129, \"let_go\": true}";
    folder.file("rec", &format!("{call}\n{end}\n"));
    assert_eq!(folder.replays("a.cotl"), said(129, "", ""), "{recording}");
    // And so of a script that was changed.
    folder.steps("b.cotl", &format!("  out.print \"here\"\n{steps}"));
    assert_eq!(folder.replays("b.cotl"), said(129, "here\n", ""));
}

#[test]
fn a_call_is_in_the_recording_before_it_is_done() {
    let folder = Folder::new("killed");
    let steps = "  file.write \"goes\" text=\"\"\n  while true { }";
    folder.steps("a.cotl", steps);
    let mut run = folder.cotl(&["run", "--record", "rec", "a.cotl"]);
    let run = run.stdout(Stdio::piped()).stderr(Stdio::piped()).started();
    folder.comes("goes");
    // The host is killed while it computes, and writes nothing more.
    signals(&run, libc::SIGKILL);
    run.ended();
    let recording = folder.read("rec");
    let last = recording.lines().nth(1).unwrap_or_default();
    assert!(
        last.starts_with("{\"call\": 0, \"action\": \"file.write\", "),
        "{recording}"
    );
}

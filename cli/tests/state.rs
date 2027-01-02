//! `cotl serve --state FOLDER` (RFC 0019, "State that stays" and "State"): kept values
//! from one host to the next, the folder that one host uses at a time, and what a file
//! with a `keep` is without a folder.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

mod common;

use common::Starts;

/// A folder of one test, which is removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let folder = common::temp_dir().join(format!("cotl-state-{}-{name}", std::process::id()));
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
    common::command(env!("CARGO_BIN_EXE_cotl"))
}

/// The host with its words, to its end.
fn served(words: &[&str]) -> Output {
    cotl().arg("serve").args(words).ended()
}

/// The host on files of rules with a folder of state, and the lines of a file as the
/// events `tick`, to its end.
fn ticked(state: &str, files: &[&str], lines: &str) -> Output {
    let mut words = vec!["--state", state, "--lines", "tick"];
    words.extend(files);
    words.extend(["--", "cat", lines]);
    served(&words)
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

const COUNTS: &str = r#"keep count = 0
keep seen = []
keep since = none

on tick {
  set count += 1
  set seen += [event.line]
  if since == none { set since = {first: event.line, waited: 1500ms} }
  out.print f"{count}: {json.text(seen)} since {since.first} {since.waited}"
}
"#;

#[test]
fn what_is_kept_is_there_when_the_host_starts_again() {
    let scratch = Scratch::new("again");
    let file = scratch.file("rules.cotl", COUNTS);
    let (first, second) = (
        scratch.file("first", "a\nb\n"),
        scratch.file("second", "c\n"),
    );
    let state = scratch.path("state");
    let ended = ticked(&state, &[&file], &first);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(
        out(&ended),
        "1: [\"a\"] since a 1500ms\n2: [\"a\", \"b\"] since a 1500ms\n"
    );
    // The folder is the host's: what says so, and one file for the file of rules.
    let names = held(&state);
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(names.contains(&"cotl-state".to_owned()));
    assert!(names.iter().any(|name| name.ends_with(".state")));
    assert_eq!(
        std::fs::read_to_string(Path::new(&state).join("cotl-state")).expect("there"),
        "cotl state 2\n"
    );
    // A second host goes on from there, with each value of the kind that it was.
    let ended = ticked(&state, &[&file], &second);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(out(&ended), "3: [\"a\", \"b\", \"c\"] since a 1500ms\n");
    assert_eq!(held(&state).len(), 2);
}

#[test]
fn a_kept_value_stays_where_a_keep_of_its_name_remains() {
    let scratch = Scratch::new("remains");
    let file = scratch.file("rules.cotl", COUNTS);
    let lines = scratch.file("lines", "a\n");
    let state = scratch.path("state");
    assert_eq!(ticked(&state, &[&file], &lines).status.code(), Some(0));
    // The file changes: `count` stays with another value after `keep`, `seen` goes,
    // and comes back later as what its `keep` says then.
    let changed = "keep count = 100\n\non tick {\n  set count += 1\n  out.print f\"{count}\"\n}\n";
    scratch.file("rules.cotl", changed);
    let ended = ticked(&state, &[&file], &lines);
    assert_eq!(out(&ended), "2\n", "{}", err(&ended));
    let again = "keep count = 100\nkeep seen = [\"new\"]\n\non tick {\n  set count += 1\n  out.print f\"{count} {json.text(seen)}\"\n}\n";
    scratch.file("rules.cotl", again);
    let ended = ticked(&state, &[&file], &lines);
    assert_eq!(out(&ended), "3 [\"new\"]\n", "{}", err(&ended));
    // A file that has no `keep` any more keeps nothing, and its file of state goes.
    scratch.file("rules.cotl", "on tick {\n  out.print \"none\"\n}\n");
    let ended = ticked(&state, &[&file], &lines);
    assert_eq!(out(&ended), "none\n", "{}", err(&ended));
    assert_eq!(held(&state), ["cotl-state"]);
}

#[test]
fn a_keep_without_a_folder_is_an_error_of_the_file() {
    let scratch = Scratch::new("without");
    let file = scratch.file("rules.cotl", COUNTS);
    let ended = served(&[&file, "--lines", "tick", "--", "true"]);
    assert_eq!(ended.status.code(), Some(2));
    let said = err(&ended);
    assert!(
        said.contains(
            "rules.cotl:1:1: error not_here: the place `serve` does not keep, and takes no `keep`"
        ),
        "{said}"
    );
    assert!(
        said.ends_with("cotl serve: with --state FOLDER the place keeps, in that folder\n"),
        "{said}"
    );
    // The file is right as the tool reads it: whether a host is given a folder is a
    // matter of its start.
    let checked = cotl()
        .args(["check", &file, "--place", "serve", "--lines", "tick"])
        .ended();
    assert_eq!(checked.status.code(), Some(0), "{}", out(&checked));
    // The file of a place that keeps needs the folder too.
    let place = scratch.file(
        "place.json",
        r#"{"place": "mine", "level": 2, "packs": ["out"], "units": 100000, "calls": 100, "keeps": true}"#,
    );
    let ended = served(&[&file, "--place", &place, "--lines", "tick", "--", "true"]);
    assert_eq!(ended.status.code(), Some(2));
    assert!(err(&ended).contains("--state FOLDER"), "{}", err(&ended));
    // The host says so where a folder takes an error of a file away, whatever else
    // the file has, and as an object where it speaks JSON.
    let more = scratch.file(
        "more.cotl",
        "keep count = 0\n\non tick {\n  set count += 1\n  nothing.here 1\n}\n",
    );
    let ended = served(&[&more, "--lines", "tick", "--", "true"]);
    assert_eq!(ended.status.code(), Some(2));
    let said = err(&ended);
    assert!(said.contains("error no_action: "), "{said}");
    assert!(
        said.ends_with("cotl serve: with --state FOLDER the place keeps, in that folder\n"),
        "{said}"
    );
    let ended = served(&["--json", &more, "--lines", "tick", "--", "true"]);
    assert_eq!(ended.status.code(), Some(2));
    assert!(
        err(&ended).ends_with(
            "{\"kind\": \"host\", \"message\": \"with --state FOLDER the place keeps, in that folder\"}\n"
        ),
        "{}",
        err(&ended)
    );
    // A file that a folder takes no error from is told of none: one without a
    // `keep`, and one with a `keep` at a place of level 1, which takes none.
    let other = scratch.file("other.cotl", "on tick {\n  nothing.here 1\n}\n");
    // Of two files, one that a folder mends and one that it does not, the host
    // says so in either order: once, after the errors of both.
    for files in [[&more, &other], [&other, &more]] {
        let ended = served(&[files[0], files[1], "--lines", "tick", "--", "true"]);
        assert_eq!(ended.status.code(), Some(2), "{files:?}");
        let said = err(&ended);
        assert_eq!(said.matches("--state FOLDER").count(), 1, "{said}");
        assert!(
            said.ends_with("cotl serve: with --state FOLDER the place keeps, in that folder\n"),
            "{said}"
        );
    }
    let low = scratch.file(
        "low.json",
        r#"{"place": "low", "level": 1, "packs": [], "units": 1000, "calls": 10}"#,
    );
    let values = scratch.file("values.cotl", "keep count = 0\nfn twice(n) = n * 2\n");
    for words in [
        vec![other.as_str(), "--lines", "tick", "--", "true"],
        vec![
            values.as_str(),
            "--place",
            &low,
            "--lines",
            "tick",
            "--",
            "true",
        ],
    ] {
        let ended = served(&words);
        assert_eq!(ended.status.code(), Some(2), "{words:?}");
        let said = err(&ended);
        assert!(said.contains(": error "), "{said}");
        assert!(!said.contains("--state FOLDER"), "{said}");
    }
}

#[test]
fn one_host_uses_a_folder_and_a_folder_of_other_things_is_none() {
    let scratch = Scratch::new("one");
    let file = scratch.file("rules.cotl", COUNTS);
    let lines = scratch.file("lines", "a\n");
    // A folder that holds other things is not written into.
    let other = scratch.path("other");
    std::fs::create_dir_all(&other).expect("made");
    std::fs::write(Path::new(&other).join("notes.txt"), "mine").expect("written");
    let ended = ticked(&other, &[&file], &lines);
    assert_eq!(ended.status.code(), Some(2));
    assert!(
        err(&ended).contains("the folder holds other things"),
        "{}",
        err(&ended)
    );
    assert_eq!(out(&ended), "");
    assert_eq!(held(&other), ["notes.txt"]);
    // A file with an error makes no folder.
    let bad = scratch.file("bad.cotl", "keep count = \n");
    let unmade = scratch.path("unmade");
    assert_eq!(ticked(&unmade, &[&bad], &lines).status.code(), Some(2));
    assert!(!Path::new(&unmade).exists());
    // While a host runs, a second one with its folder does nothing.
    let state = scratch.path("state");
    let stays = scratch.file("stays.cotl", "on tick {\n  out.print \"began\"\n}\n");
    let mut first = cotl()
        .args(["serve", "--state", &state, "--lines", "tick", &stays, "--"])
        .args(["sh", "-c", "echo a; exec sleep 30"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .started();
    let began = first.printed().line();
    assert_eq!(began, "began\n");
    let second = ticked(&state, &[&file], &lines);
    assert_eq!(second.status.code(), Some(2));
    assert!(
        err(&second).contains("another host uses the folder"),
        "{}",
        err(&second)
    );
    assert_eq!(out(&second), "");
    let sent = Command::new("kill")
        .args(["-TERM", &first.id().to_string()])
        .status()
        .expect("kill starts");
    assert!(sent.success());
    first.status();
    // Once it has ended, the folder is free.
    assert_eq!(ticked(&state, &[&file], &lines).status.code(), Some(0));
}

#[test]
fn what_is_kept_and_not_written_is_told_once_and_the_host_goes_on() {
    let scratch = Scratch::new("unwritten");
    let file = scratch.file(
        "rules.cotl",
        "keep count = 0\n\non tick {\n  set count += 1\n  out.print f\"{count}\"\n}\n",
    );
    let state = scratch.path("state");
    // The source takes the folder away before its first line, so that nothing of
    // it can be written: the host has made the folder by then.
    let source = r#"mv "$1" "$1.away"; echo a; sleep 0.3; echo b"#;
    let words = |json: &'static [&'static str]| {
        let mut words = json.to_vec();
        words.extend(["--state", &state, "--lines", "tick", &file]);
        words.extend(["--", "sh", "-c", source, "sh", &state]);
        served(&words)
    };
    let ended = words(&[]);
    // The host goes on with what it keeps in memory, and says once what it could
    // not write, for the two events: with the name of the tool before it once.
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(out(&ended), "1\n2\n");
    let no_folder =
        std::fs::File::create(Path::new(&state).join("none")).expect_err("the folder is not there");
    let said = err(&ended);
    assert_eq!(said.lines().count(), 1, "{said}");
    let begins = format!("cotl serve: what is kept is not written, and is tried again: {state}/");
    assert!(said.starts_with(&begins), "{said}");
    assert!(said.ends_with(&format!(".state: {no_folder}\n")), "{said}");
    // As an object where the host speaks JSON, without the name of the tool.
    std::fs::remove_dir_all(format!("{state}.away")).expect("the folder that was taken away");
    let ended = words(&["--json"]);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    let said = err(&ended);
    let told: Vec<&str> = said
        .lines()
        .filter(|line| line.starts_with("{\"kind\": \"host\""))
        .collect();
    assert_eq!(told.len(), 1, "{said}");
    let begins = format!(
        "{{\"kind\": \"host\", \"message\": \"what is kept is not written, and is tried again: {state}/"
    );
    assert!(told[0].starts_with(&begins), "{said}");
}

#[test]
fn what_a_run_set_is_written_before_it_uses_an_action() {
    let scratch = Scratch::new("killed");
    let file = scratch.file(
        "rules.cotl",
        "keep count = 0\n\non tick when event.line != \"\" {\n  set count += 1\n  out.print f\"{count}\"\n}\n",
    );
    let state = scratch.path("state");
    // The source gives one event and stays: it writes an empty line each second, which
    // sets nothing off, and which ends it once nothing reads its lines any more. The
    // rule sets a value and then prints. Once that line is read here, the host is
    // killed, in the middle of the turn or after it. The run waits for no time behind
    // the line: one that did would be written down where it waits by a host that is
    // killed a moment late, and the next host would take that run up and, with a run
    // of the rule going, take no event of the rule.
    let mut host = cotl()
        .args(["serve", "--state", &state, "--lines", "tick", &file, "--"])
        .args(["sh", "-c", "echo a; while sleep 1; do echo; done"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .started();
    let printed = host.printed().line();
    assert_eq!(printed, "1\n");
    host.kill().expect("killed");
    host.status();
    // What was set before the line was printed is there for the next host.
    let lines = scratch.file("lines", "b\n");
    let ended = signalled_after_a_line(&[
        "--state", &state, "--lines", "tick", &file, "--", "cat", &lines,
    ]);
    assert_eq!(ended, "2\n");
}

/// The pack of a source whose event `job` takes an answer with a count.
const ASKS: &str = r#"{
  "pack": "asks", "version": 1,
  "events": [
    {"name": "job", "fields": {"type": "object"},
     "answers": [
       {"name": "done", "main": "count",
        "params": {"type": "object", "properties": {"count": {"type": "integer"}}, "required": ["count"]}}
     ],
     "combine": "first"}
  ]
}"#;

/// A rule that counts an event into a kept value and answers with the count, and
/// one that answers with the count as it is.
const ANSWERED: &str = "keep count = 0\n\n\
    on job when event.counted {\n  set count += 1\n  return done(count)\n}\n\n\
    on job when not event.counted => done(count)\n";

/// A source of `sh` that says events without end, fifty in one write, and writes
/// each line that it hears into the file of its first word.
const FLOOD: &str = r#"heard="$1"
printf '%s\n' '{"kind": "hello", "protocol": 0, "pack": "asks", "version": 1}'
IFS= read -r watches || exit 3
(
  n=0
  while :; do
    lines=""
    for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 \
             26 27 28 29 30 31 32 33 34 35 36 37 38 39 40 41 42 43 44 45 46 47 48 49 50; do
      n=$((n + 1))
      lines="$lines{\"kind\": \"event\", \"event\": $n, \"name\": \"job\", \"fields\": {\"counted\": true}}
"
    done
    printf '%s' "$lines" || exit 0
  done
) &
while IFS= read -r line; do printf '%s\n' "$line" >> "$heard"; done
"#;

/// A source of `sh` that asks once for the count as it is, and writes the answer
/// into the file of its first word.
const ASKED_ONCE: &str = r#"heard="$1"
printf '%s\n' '{"kind": "hello", "protocol": 0, "pack": "asks", "version": 1}'
IFS= read -r watches || exit 3
printf '%s\n' '{"kind": "event", "event": "now", "name": "job", "fields": {"counted": false}}'
IFS= read -r line || exit 3
printf '%s\n' "$line" > "$heard"
"#;

/// The counts of the answers in a file of lines that a source heard.
fn counts(heard: &str) -> Vec<u64> {
    let lines = std::fs::read_to_string(heard).unwrap_or_default();
    lines
        .lines()
        .filter_map(|line| {
            let count = line.split("\"count\": ").nth(1)?;
            count.trim_end_matches('}').parse().ok()
        })
        .collect()
}

#[test]
fn a_host_that_is_killed_has_answered_nothing_that_the_folder_has_not_got() {
    use std::time::{Duration, Instant};
    let scratch = Scratch::new("ahead");
    let rules = scratch.file("rules.cotl", ANSWERED);
    let pack = scratch.file("pack.json", ASKS);
    // The host is killed while events come without end, once its source has heard so
    // many answers: early, and in the middle of what it takes together.
    for (round, after) in [1usize, 70, 333].into_iter().enumerate() {
        // The folder is on the disk of the build, where a writing takes its while:
        // under the system's folder for such files it may take none, and a host
        // that said an answer too early would have written by the time it is killed.
        let state = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("cotl-state-ahead-{}-{round}", std::process::id()));
        let _ = std::fs::remove_dir_all(&state);
        let state_path = state.to_str().expect("a path of UTF-8");
        let heard = scratch.path(&format!("heard-{round}"));
        let mut host = cotl()
            .args([
                "serve", "--state", state_path, &rules, "--pack", &pack, "--",
            ])
            .args(["sh", "-c", FLOOD, "sh", &heard])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .started();
        let begun = Instant::now();
        while counts(&heard).len() < after {
            assert!(
                begun.elapsed() < Duration::from_secs(60),
                "the source heard {} answers in a minute",
                counts(&heard).len()
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        host.kill().expect("killed");
        host.status();
        // The source ends with its input, and writes down what it had read by then.
        let mut had = counts(&heard).len();
        loop {
            std::thread::sleep(Duration::from_millis(200));
            let has = counts(&heard).len();
            if has == had {
                break;
            }
            had = has;
        }
        let said = counts(&heard);
        // Each answer is the count after its event: none is missing, and none twice.
        assert_eq!(said, (1..=said.len() as u64).collect::<Vec<u64>>());
        let highest = said.len() as u64;

        // The next host has in the folder at least what the last answer said.
        let now = scratch.path(&format!("now-{round}"));
        let ended = cotl()
            .args([
                "serve", "--state", state_path, &rules, "--pack", &pack, "--",
            ])
            .args(["sh", "-c", ASKED_ONCE, "sh", &now])
            .ended();
        assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
        let kept = counts(&now);
        assert_eq!(kept.len(), 1, "{}", err(&ended));
        assert!(
            kept[0] >= highest,
            "round {round}: the folder has {}, and the source had heard {highest}",
            kept[0]
        );
        let _ = std::fs::remove_dir_all(&state);
    }
}

/// Starts the host, reads one line of what it prints, and ends it with TERM.
fn signalled_after_a_line(words: &[&str]) -> String {
    let mut host = cotl()
        .arg("serve")
        .args(words)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .started();
    let printed = host.printed().line();
    let sent = Command::new("kill")
        .args(["-TERM", &host.id().to_string()])
        .status()
        .expect("kill starts");
    assert!(sent.success());
    host.status();
    printed
}

#[test]
fn a_set_past_what_the_place_keeps_fails_and_the_host_goes_on() {
    let scratch = Scratch::new("most");
    let file = scratch.file(
        "rules.cotl",
        "keep log = []\n\non tick {\n  set log += [event.line]\n  out.print f\"{len(log)}\"\n}\n",
    );
    let place = scratch.file(
        "place.json",
        r#"{"place": "small", "level": 2, "packs": ["out"], "units": 100000, "calls": 100, "limits": {"kept": 40}}"#,
    );
    let lines = scratch.file("lines", "aaaaaaaaaa\nbbbbbbbbbb\ncccccccccc\ndddddddddd\n");
    let state = scratch.path("state");
    let ended = served(&[
        "--state", &state, "--place", &place, "--lines", "tick", &file, "--", "cat", &lines,
    ]);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    // Two lines are kept, 3 bytes of the name and 27 of the list, and the third would
    // make 40 of the list: its run fails, and so does the fourth.
    assert_eq!(out(&ended), "1\n2\n");
    let said = err(&ended);
    assert_eq!(said.matches("failed: limit: ").count(), 2, "{said}");
    assert!(said.contains("rules.cotl:4: failed: limit: "), "{said}");
    // What was kept stays as it was, for the next host too.
    let one = scratch.file("one", "e\n");
    let ended = served(&[
        "--state", &state, "--place", &place, "--lines", "tick", &file, "--", "cat", &one,
    ]);
    assert_eq!(out(&ended), "3\n", "{}", err(&ended));
}

#[test]
fn a_value_that_is_more_than_the_place_keeps_is_made_smaller_step_by_step() {
    let scratch = Scratch::new("less");
    let file = scratch.file(
        "rules.cotl",
        "keep log = []\n\non tick when event.line == \"less\" {\n  set log = [log[0], log[1]]\n  out.print f\"{len(log)}\"\n}\n\non tick when event.line != \"less\" {\n  set log += [event.line]\n  out.print f\"{len(log)}\"\n}\n",
    );
    let place = |kept: u32| {
        format!(
            r#"{{"place": "kept", "level": 2, "packs": ["out"], "units": 100000, "calls": 100, "limits": {{"kept": {kept}}}}}"#
        )
    };
    let wide = scratch.file("wide.json", &place(1000));
    let narrow = scratch.file("narrow.json", &place(20));
    let state = scratch.path("state");
    // A host at a place that keeps much writes a list of 40 bytes under its name.
    let lines = scratch.file("lines", "aaaaaaaaaa\nbbbbbbbbbb\ncccccccccc\n");
    let ended = served(&[
        "--state", &state, "--place", &wide, "--lines", "tick", &file, "--", "cat", &lines,
    ]);
    assert_eq!(out(&ended), "1\n2\n3\n", "{}", err(&ended));
    // At a place that keeps 20 bytes, the list is made 27 bytes: more than the place
    // keeps, and less than was kept, so it is taken. One more element would make it
    // more than it is, and is refused. The same two once more are no more.
    let lines = scratch.file("again", "less\ndddddddddd\nless\n");
    let ended = served(&[
        "--state", &state, "--place", &narrow, "--lines", "tick", &file, "--", "cat", &lines,
    ]);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(out(&ended), "2\n2\n", "{}", err(&ended));
    let said = err(&ended);
    assert_eq!(said.matches("failed: limit: ").count(), 1, "{said}");
    assert!(said.contains("rules.cotl:9: failed: limit: "), "{said}");
    // The host after that one reads the two, which are still more than it keeps.
    let lines = scratch.file("last", "less\n");
    let ended = served(&[
        "--state", &state, "--place", &narrow, "--lines", "tick", &file, "--", "cat", &lines,
    ]);
    assert_eq!(out(&ended), "2\n", "{}", err(&ended));
    assert_eq!(err(&ended), "");
}

#[test]
fn a_place_of_a_file_keeps_no_more_than_the_place_serve() {
    let scratch = Scratch::new("widest");
    let file = scratch.file(
        "rules.cotl",
        "keep n = 0\n\non tick {\n  set n += 1\n  out.print f\"{n}\"\n}\n",
    );
    let place = |kept: u32| {
        format!(
            r#"{{"place": "kept", "level": 2, "packs": ["out"], "units": 100000, "calls": 100, "limits": {{"kept": {kept}}}}}"#
        )
    };
    let state = scratch.path("state");
    let lines = scratch.file("lines", "e\n");
    // What the place `serve` keeps for a file, and no byte more, where the line of the
    // file names the place.
    let most = scratch.file("most.json", &place(16 << 20));
    let ended = served(&[
        "--state", &state, "--place", &most, "--lines", "tick", &file, "--", "cat", &lines,
    ]);
    assert_eq!(out(&ended), "1\n", "{}", err(&ended));
    let more = scratch.file("more.json", &place((16 << 20) + 1));
    let named = scratch.file(
        "named.cotl",
        "place \"more.json\" lines tick\n\nkeep n = 0\n\non tick {\n  set n += 1\n  out.print f\"{n}\"\n}\n",
    );
    let ended = served(&["--state", &state, &named, "--", "cat", &lines]);
    assert_eq!(ended.status.code(), Some(2));
    assert_eq!(out(&ended), "");
    assert_eq!(
        err(&ended),
        format!(
            "{named}:1:7: error not_here: the file `more.json` cannot be taken: the place has \
             more than the place `serve` may have: `limits.kept` 16777217, past 16777216\n    \
             hint: `--place FILE` on the command line may raise `limits`, and the line of a \
             file may not\n"
        )
    );
    // The person who starts the host raises it, be the file named in the line as well.
    let state = scratch.path("raised");
    let ended = served(&[
        "--state", &state, "--place", &more, &named, "--", "cat", &lines,
    ]);
    assert_eq!(out(&ended), "1\n", "{}", err(&ended));
}

/// With the limits raised by the command line a host keeps, and takes up, more than the
/// place `serve` does, and hears lines that are longer than a text may be there. The uses
/// that it does beside one another have the limits as well.
#[test]
fn the_command_line_raises_the_limits_of_a_host() {
    const LONG: usize = 68_000_000;
    let scratch = Scratch::new("raised");
    let place = scratch.file(
        "raised.json",
        r#"{"place": "raised", "level": 2, "packs": ["file", "out"], "units": 1000000000,
            "calls": 100000, "parallel": 4, "limits": {"text": 70000000, "kept": 70000000, "list": 1100000}}"#,
    );
    let file = scratch.file(
        "rules.cotl",
        "keep long = \"\"\n\naction size(n: int) {\n  return len([x for x in range(0, 1000000 + n)])\n}\n\n\
         on tick {\n  size n each n in [1, 2] parallel 2 as sizes\n  \
         out.print f\"{len(long)} {len(event.line)} {json.text(sizes)}\"\n  set long = event.line\n}\n",
    );
    let lines = scratch.file("lines", &format!("{}\n", "a".repeat(LONG)));
    let state = scratch.path("state");
    // A reader of the file has the same place, and a host without a folder is told of it.
    let checked = cotl()
        .args(["check", "--place", &place, "--lines", "tick", &file])
        .ended();
    assert_eq!(out(&checked), "ok: 1 file\n");
    let ended = served(&["--place", &place, "--lines", "tick", &file, "--", "true"]);
    assert_eq!(ended.status.code(), Some(2));
    assert!(
        err(&ended).ends_with("cotl serve: with --state FOLDER the place keeps, in that folder\n"),
        "{}",
        err(&ended)
    );
    for before in [0, LONG] {
        let ended = served(&[
            "--state", &state, "--place", &place, "--lines", "tick", &file, "--", "cat", &lines,
        ]);
        assert_eq!(
            (out(&ended), err(&ended)),
            (
                format!("{before} {LONG} [1000001, 1000002]\n"),
                String::new()
            )
        );
    }
}

#[test]
fn a_kept_value_of_a_used_file_is_one_for_every_file_that_uses_it() {
    let scratch = Scratch::new("used");
    scratch.file(
        "counter.cotl",
        "keep count = 0\n\naction bump() {\n  set count += 1\n  return count\n}\n",
    );
    let one = scratch.file(
        "one.cotl",
        "use \"counter.cotl\" as counter\nkeep count = 10\n\non tick {\n  set count += 1\n  counter.bump as all\n  out.print f\"one {count} of {all}\"\n}\n",
    );
    let two = scratch.file(
        "two.cotl",
        "use \"counter.cotl\" as counter\n\non tick {\n  counter.bump as all\n  out.print f\"two of {all}\"\n}\n",
    );
    let lines = scratch.file("lines", "a\n");
    let state = scratch.path("state");
    let ended = ticked(&state, &[&one, &two], &lines);
    assert_eq!(out(&ended), "one 11 of 1\ntwo of 2\n", "{}", err(&ended));
    let ended = ticked(&state, &[&one, &two], &lines);
    assert_eq!(out(&ended), "one 12 of 3\ntwo of 4\n", "{}", err(&ended));
    // The file that is used has a file of state of its own, beside that of `one`.
    assert_eq!(held(&state).len(), 3);
}

#[test]
fn a_try_says_what_a_run_would_keep() {
    let scratch = Scratch::new("try");
    let file = scratch.file("rules.cotl", COUNTS);
    let tried = cotl()
        .args([
            "try",
            &format!("{file}:5"),
            "--place",
            "serve",
            "--lines",
            "tick",
        ])
        .args(["--event", r#"{"line": "z"}"#, "--assume", "count=41"])
        .ended();
    assert_eq!(tried.status.code(), Some(0), "{}", err(&tried));
    let said = out(&tried);
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(lines[0], "on tick: set off");
    assert!(
        lines[1].ends_with("out.print \"42: [\\\"z\\\"] since z 1500ms\""),
        "{said}"
    );
    assert_eq!(
        lines[2..],
        [
            "keeps count = 42",
            "keeps seen = [\"z\"]",
            "keeps since = {first: \"z\", waited: 1500ms}",
            "gives none",
            "used 30 of 10,000,000 units, 1 of 10,000 calls"
        ]
    );
    let tried = cotl()
        .args([
            "try",
            &format!("{file}:5"),
            "--json",
            "--place",
            "serve",
            "--lines",
            "tick",
        ])
        .args(["--event", r#"{"line": "z"}"#, "--assume", "count=41"])
        .ended();
    let said = out(&tried);
    assert!(
        said.contains(r#"{"kind": "keeps", "name": "count", "value": 42}"#),
        "{said}"
    );
    assert!(
        said.contains(
            r#"{"kind": "keeps", "name": "since", "value": {"first": "z", "waited": 1.5}}"#
        ),
        "{said}"
    );
}

#[test]
fn a_host_that_works_its_runs_out_reads_the_folder_and_writes_nothing() {
    let scratch = Scratch::new("dry");
    let file = scratch.file("rules.cotl", COUNTS);
    let lines = scratch.file("lines", "a\nb\n");
    let state = scratch.path("state");
    // Without a folder that is there, nothing is kept, and no folder is made. What a
    // run set is there for the runs after it, for as long as the host runs.
    let dry = |lines: &str| {
        served(&[
            "--dry-run",
            "--state",
            &state,
            "--lines",
            "tick",
            &file,
            "--",
            "cat",
            lines,
        ])
    };
    let printed = |ended: &Output| -> Vec<String> {
        let said = out(ended);
        let lines = said.lines().map(|line| {
            let call = line
                .rsplit_once("rules.cotl:")
                .map_or(line, |(_, rest)| rest);
            call.to_owned()
        });
        lines.collect()
    };
    let ended = dry(&lines);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(
        printed(&ended),
        [
            r#"9: out.print "1: [\"a\"] since a 1500ms""#,
            r#"9: out.print "2: [\"a\", \"b\"] since a 1500ms""#,
        ]
    );
    assert!(!Path::new(&state).exists());
    // With the folder of a host, it begins from what that host kept, and the folder
    // stays as it was.
    assert_eq!(ticked(&state, &[&file], &lines).status.code(), Some(0));
    let before = held(&state);
    let bytes = |name: &String| std::fs::read(Path::new(&state).join(name)).expect("there");
    let kept: Vec<Vec<u8>> = before.iter().map(bytes).collect();
    let one = scratch.file("one", "c\n");
    let ended = dry(&one);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(
        printed(&ended),
        [r#"9: out.print "3: [\"a\", \"b\", \"c\"] since a 1500ms""#]
    );
    assert_eq!(held(&state), before);
    assert_eq!(before.iter().map(bytes).collect::<Vec<_>>(), kept);
    // It takes the folder from no host: one that runs has it, and this one reads.
    let stays = scratch.file("stays.cotl", "on tick {\n  out.print \"began\"\n}\n");
    let mut first = cotl()
        .args(["serve", "--state", &state, "--lines", "tick", &stays, "--"])
        .args(["sh", "-c", "echo a; exec sleep 30"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .started();
    let began = first.printed().line();
    assert_eq!(began, "began\n");
    let ended = dry(&one);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(printed(&ended).len(), 1);
    let sent = Command::new("kill")
        .args(["-TERM", &first.id().to_string()])
        .status()
        .expect("kill starts");
    assert!(sent.success());
    first.status();
    // A folder that is no host's is refused, as it is by a host that keeps.
    let other = scratch.path("other");
    std::fs::create_dir_all(&other).expect("made");
    std::fs::write(Path::new(&other).join("notes.txt"), "mine").expect("written");
    let ended = served(&[
        "--dry-run",
        "--state",
        &other,
        "--lines",
        "tick",
        &file,
        "--",
        "cat",
        &one,
    ]);
    assert_eq!(ended.status.code(), Some(2));
    assert!(
        err(&ended).contains("the folder holds other things"),
        "{}",
        err(&ended)
    );
}

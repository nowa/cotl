//! `cotl serve --record`, and the play of what it wrote (RFC 0019, "Recording"): a host is
//! recorded, and the same rules then do in the play what they did in the host.

use std::fs;
use std::io::{BufRead as _, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

mod common;

use common::Starts;
use cotl_core::{Limits, Record, Value};

/// A folder of one test, which is removed when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let at = common::temp_dir().join(format!("cotl-recorded-{}-{name}", std::process::id()));
        fs::create_dir(&at).expect("a folder of its own");
        Self(at)
    }

    fn file(&self, name: &str, text: &str) {
        fs::write(self.0.join(name), text).expect("a file");
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.0.join(name)).expect("the file")
    }

    fn tool(&self, words: &[&str]) -> Command {
        let mut tool = common::command(env!("CARGO_BIN_EXE_cotl"));
        tool.args(words).current_dir(&self.0);
        tool
    }

    /// The host with these words, recorded into `made.jsonl`, to its end.
    fn serves(&self, words: &[&str]) -> Output {
        let mut all = vec!["serve", "--record", "made.jsonl"];
        all.extend(words);
        self.tool(&all).ended()
    }

    /// As [`Folder::plays`], with the seconds that a processor worked for the play. What else
    /// the machine does then adds next to nothing to them.
    fn works(&self, words: &[&str]) -> (Option<i32>, String, f64) {
        let mut shell = common::command("sh");
        let steps = "\"$@\" > said; status=$?; times; exit $status";
        shell.args(["-c", steps, "sh", env!("CARGO_BIN_EXE_cotl"), "try"]);
        shell.args(words).current_dir(&self.0).env("LC_ALL", "C");
        let ended = shell.ended();
        assert_eq!(text(&ended.stderr), "", "{words:?}");
        // The second line is that of the programs which the shell started, as `0m1.25s 0m0.1s`.
        let times = text(&ended.stdout);
        let of = |time: &str| {
            let (minutes, seconds) = time.strip_suffix('s')?.split_once('m')?;
            Some(minutes.parse::<f64>().ok()? * 60.0 + seconds.parse::<f64>().ok()?)
        };
        let worked = times.lines().nth(1).expect(&times);
        let worked = worked
            .split_whitespace()
            .map(|time| of(time).expect(&times));
        (ended.status.code(), self.read("said"), worked.sum())
    }

    /// What a play of a file of events says, and its status.
    fn plays(&self, words: &[&str]) -> (Option<i32>, String) {
        let ended = self.tool(&["try"]).args(words).ended();
        assert_eq!(text(&ended.stderr), "", "{words:?}");
        (ended.status.code(), text(&ended.stdout))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("text")
}

fn records(lines: &str) -> Vec<Record> {
    let read = |line| Record::from_json(line, Limits::default()).expect(line);
    lines.lines().map(read).collect()
}

/// The place of the host, where a `for` may go through what a program prints.
const LEVEL_3: &str = r#"{"place": "serve", "level": 3, "packs": ["clock", "env", "file", "files", "proc", "out", "script"],
 "only": ["clock.*", "env", "file.*", "files.*", "proc.*", "out.*", "script.path", "script.dir"], "parallel": 64, "limits": {"text": 1048576}}"#;

/// What the rules printed, by the calls of a play.
fn printed(play: &str) -> String {
    let calls = play
        .lines()
        .filter_map(|line| line.split_once(": out.print ").map(|(_, said)| said));
    calls
        .map(|said| {
            let said = said.split(" (").next().unwrap_or(said);
            let Ok(Value::Text(said)) = Value::from_json(said, Limits::default()) else {
                panic!("{said}");
            };
            format!("{}\n", said.as_str())
        })
        .collect()
}

const HALL: &str = r#"place "place.json" lines motion

let shown = ["HOME", "NONE_OF_IT"]

on motion mode restart when file.exists("rules.cotl") {
  defer { out.print f"tidy {event.line}" }
  proc.run ["true"]
  wait 30ms
  wait until file.exists("flag") up to 20s
  for name in shown { out.print f"{name} {env(name) != none}" }
  proc.start ["printf", "a\\nb\\n"] output="read" as made
  for line in proc.lines(made) { out.print f"{line} of {event.line} in {script.dir}" }
  let gone = file.read("gone") ?? "gone"
  proc.read ["sh", "-c", "exit 3"] else { out.print f"{gone}: {failed.code}" }
}

on motion mode queue 5 {
  let since = clock.now
  proc.read ["cat", "count"] as count
  file.write "count" text=text(int(count) + 1)
  out.print f"{int(count) + 1} {clock.now >= since}"
}

on clock.tick 40ms when file.exists("flag") { out.print f"tick {event.time == clock.now}" }

on motion held 20ms when file.exists("flag") { out.print "held" }
"#;

/// Everything by which rules go: events, facts that change, calls and streams, runs that a
/// `restart` ends, failures, the clock, and two waits that look again.
#[test]
fn a_host_that_was_recorded_is_played_as_it_was() {
    let folder = Folder::new("hall");
    folder.file("place.json", LEVEL_3);
    folder.file("rules.cotl", HALL);
    folder.file("count", "0");
    let source = "echo one; sleep 0.1; echo two; sleep 0.1; echo three; sleep 0.1; touch flag; echo four; sleep 0.5";
    let ended = folder.serves(&["rules.cotl", "--", "sh", "-c", source]);
    assert_eq!(text(&ended.stderr), "");
    assert_eq!(ended.status.code(), Some(0));
    let said = text(&ended.stdout);
    for line in ["tidy one", "HOME true", "held", "4 true"] {
        assert!(
            said.lines().any(|of| of == line),
            "{line}\nis not in\n{said}"
        );
    }

    // The world of the play is the recording: what the files are now does not count.
    fs::remove_file(folder.0.join("flag")).expect("the file");
    let (status, play) = folder.plays(&["--events", "made.jsonl", "rules.cotl"]);
    assert_eq!(status, Some(0), "{play}");
    // A recording has when each call began. A call of a run whose program is still to be stopped
    // takes as long, and one of another run may print before it.
    let in_order = |lines: &str| {
        let mut lines: Vec<String> = lines.lines().map(str::to_owned).collect();
        lines.sort();
        lines
    };
    assert_eq!(in_order(&printed(&play)), in_order(&said), "{play}");
    assert!(
        play.contains(": the recording ends with its host\n"),
        "{play}"
    );
    // How far a run came before the next event ended it is another each time.
    let last = play.lines().last().unwrap_or_default();
    assert!(
        last.contains(": a run used at most ") && last.ends_with(" calls"),
        "{play}"
    );
    assert!(!play.contains("(not in the recording)"), "{play}");
    assert_eq!(
        folder.plays(&["--events", "made.jsonl", "rules.cotl"]),
        (status, play)
    );

    // The file is its owner's, and has a line for each call before what became of it.
    let mode = fs::metadata(folder.0.join("made.jsonl"))
        .expect("the file")
        .permissions();
    assert_eq!(mode.mode() & 0o777, 0o600);
    let made = records(&folder.read("made.jsonl"));
    assert!(matches!(made[0].get_str("recording"), Some(Value::Int(1))));
    let mut calls = Vec::new();
    let mut before = -1.0;
    for line in &made {
        let at = match line.get_str("at").expect("a time") {
            Value::Int(at) => *at as f64,
            Value::Num(at) => at.get(),
            other => panic!("{other:?}"),
        };
        assert!(at >= before);
        before = at;
        if let Some(Value::Int(call)) = line.get_str("call") {
            calls.push(*call);
        }
        if let Some(Value::Int(call)) = line.get_str("ended").or(line.get_str("given_up")) {
            assert!(calls.contains(call));
        }
    }
    assert_eq!(calls, (1..=calls.len() as i64).collect::<Vec<_>>());
}

const STAYS: &str = r#"place "place.json" lines go

keep turn = 0

on go mode queue 3 {
  defer { proc.run ["true", "tidy"] }
  set turn += 1
  out.print f"turn {turn} for {event.line}"
  if turn == 2 { wait 10m }
  proc.run ["true", "end"]
}
"#;

/// A host that is ended by a signal while a run waits, and the one that goes on from there:
/// each recording has what the host kept at its beginning, and the end of the host.
#[test]
fn a_host_that_goes_on_from_another_is_played_from_what_was_kept() {
    let folder = Folder::new("state");
    folder.file(
        "place.json",
        &LEVEL_3.replace("\"parallel\"", "\"keeps\": true, \"parallel\""),
    );
    folder.file("rules.cotl", STAYS);
    let served = |name: &str, there: &str| {
        let source = "echo a; echo b; echo c; exec sleep 30";
        let words = ["serve", "--state", "state", "--record", name, "rules.cotl"];
        let mut tool = folder.tool(&words);
        tool.args(["--", "sh", "-c", source]);
        tool.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let host = tool.started();
        // The line of a call is with the system before the call is done, and the one of its
        // end once the host waits: by then the run waits too.
        let until = Instant::now() + Duration::from_secs(60);
        loop {
            let made = fs::read_to_string(folder.0.join(name)).unwrap_or_default();
            let is_there = made
                .split_once(there)
                .is_some_and(|(_, rest)| there.is_empty() || rest.contains("\"ended\": "));
            if made.matches("\"event\": ").count() == 3 && is_there {
                break;
            }
            assert!(Instant::now() < until, "{made}");
            std::thread::sleep(Duration::from_millis(5));
        }
        let sent = Command::new("kill")
            .args(["-TERM", &host.id().to_string()])
            .status();
        assert!(sent.expect("kill starts").success());
        host.ended()
    };
    let first = served("first.jsonl", "turn 2 for b");
    assert_eq!(text(&first.stdout), "turn 1 for a\nturn 2 for b\n");
    let second = served("second.jsonl", "");
    assert_eq!(text(&second.stdout), "");

    let (status, play) = folder.plays(&["--events", "first.jsonl", "rules.cotl"]);
    assert_eq!(status, Some(0), "{play}");
    assert_eq!(printed(&play), text(&first.stdout));
    assert!(
        play.contains("is kept as it waits, for the next host\n"),
        "{play}"
    );
    let (status, play) = folder.plays(&["--events", "second.jsonl", "rules.cotl"]);
    assert_eq!(status, Some(0), "{play}");
    assert!(
        play.starts_with("0s: rules.cotl:5: run 1 goes on from where it waited\n"),
        "{play}"
    );
    assert!(
        play.contains("the event waits for the end of run 1\n"),
        "{play}"
    );
    let kept = r#""kept": [{"file": 0, "values": {"turn": 2}, "waiting": {"#;
    assert!(
        folder
            .read("second.jsonl")
            .lines()
            .next()
            .is_some_and(|line| line.contains(kept))
    );
}

/// Rules that were changed are played in the situation of the recording, and what they do
/// that it does not have is told.
#[test]
fn rules_that_were_changed_are_told_what_the_recording_has() {
    let folder = Folder::new("changed");
    folder.file("place.json", LEVEL_3);
    // The second line may come while the first is still at its programs.
    let rules = r#"place "place.json" lines go

on go mode queue {
  proc.read ["sh", "-c", "echo $(($1 * 2))", "sh", event.line] as twice
  out.print f"{twice} {file.exists("rules.cotl")}"
  proc.read ["sh", "-c", "exit 3"] else { out.print failed.code }
}
"#;
    folder.file("rules.cotl", rules);
    // The source ends a while after the four prints are in the recording, however long the
    // programs took: the changed rules wait longer, and do so before the recording ends.
    let source = "echo 4; sleep 0.2; echo 5; \
                  for n in $(seq 1500); do \
                  [ \"$(grep -c out.print made.jsonl)\" -ge 4 ] && break; sleep 0.02; done; sleep 0.4";
    let ended = folder.serves(&["rules.cotl", "--", "sh", "-c", source]);
    assert_eq!(text(&ended.stdout), "8 true\nexit\n10 true\nexit\n");

    // Another wait before the call, one more call, and one that is made no more.
    let changed = rules
        .replace(
            "  proc.read [\"sh\", \"-c\", \"echo",
            "  wait 50ms\n  proc.read [\"sh\", \"-c\", \"echo",
        )
        .replace(
            "  proc.read [\"sh\", \"-c\", \"exit 3\"] else { out.print failed.code }\n",
            "  proc.run [\"more\", env(\"MORE\") ?? \"none\"]\n",
        );
    assert_eq!(changed.matches("wait 50ms").count(), 1);
    folder.file("rules.cotl", &changed);
    let words = ["--events", "made.jsonl", "rules.cotl"];
    let (status, play) = folder.plays(&words);
    assert_eq!(status, Some(0), "{play}");
    assert_eq!(printed(&play), "8 true\n10 true\n", "{play}");
    let count = |of: &str| play.matches(of).count();
    assert_eq!(
        count(": proc.run [\"more\", \"none\"] (not in the recording)\n"),
        2,
        "{play}"
    );
    assert_eq!(
        count(": env(\"MORE\") is not in the recording, and is none here\n"),
        1,
        "{play}"
    );
    assert_eq!(
        count(": 2 calls of the recording were not made, the first proc.read at "),
        1,
        "{play}"
    );
    let mut all = vec!["--json"];
    all.extend(words);
    let (_, json) = folder.plays(&all);
    let has = |of: &str| json.lines().filter(|line| line.contains(of)).count();
    assert_eq!(
        has(
            r#""with": {"command": ["more", "none"]}, "file": "rules.cotl", "line": 7, "recorded": null}"#
        ),
        2,
        "{json}"
    );
    assert_eq!(has(r#"{"kind": "not_made", "#), 1, "{json}");
    assert_eq!(has(r#""calls": 2, "first": {"at": "#), 1, "{json}");
    assert_eq!(has(r#""over": "host"}"#), 1, "{json}");
}

/// The rules of a recording do what they did, or the play says where they do not. Without
/// the files in its first line a recording is no longer held to that.
#[test]
fn a_recording_that_was_changed_is_found_out() {
    let folder = Folder::new("differs");
    folder.file(
        "rules.cotl",
        "place serve lines go\n\non go { proc.run [\"true\", event.line] }\n",
    );
    let ended = folder.serves(&["rules.cotl", "--", "echo", "one"]);
    assert_eq!(ended.status.code(), Some(0), "{}", text(&ended.stderr));
    let made = folder.read("made.jsonl");
    let plays = |changed: String| {
        folder.file("changed.jsonl", &changed);
        folder.plays(&["--events", "changed.jsonl", "rules.cotl"])
    };
    let other = made.replace(r#"["true", "one"]"#, r#"["true", "two"]"#);
    assert_ne!(other, made);
    let (status, play) = plays(other.clone());
    assert_eq!(status, Some(2), "{play}");
    let why = ": line 3: replay_differs: the rules make the call proc.run [\"true\", \"one\"] here, and the recording has the call proc.run [\"true\", \"two\"]\n";
    assert!(play.ends_with(why), "{play}");
    // Without the files the play goes on, and tells of both calls.
    let (from, to) = (
        other.find(r#", "files": ["#).expect("the files"),
        other.find("]}\n").expect("their end"),
    );
    let (status, play) = plays(format!("{}{}", &other[..from], &other[to + 1..]));
    assert_eq!(status, Some(0), "{play}");
    assert!(
        play.contains("proc.run [\"true\", \"one\"] (not in the recording)\n"),
        "{play}"
    );
    assert!(
        play.contains(": 1 call of the recording was not made, the first proc.run at "),
        "{play}"
    );

    // A host that was killed while it wrote a line leaves it as far as it is there. What
    // the rules did beyond that nobody knows.
    let whole = made.lines().count();
    for lines in 1..whole {
        let mut cut: Vec<&str> = made.lines().take(lines + 1).collect();
        let last = cut.pop().expect("a line");
        for end in [0, last.len() / 2] {
            let (status, play) = plays(format!("{}\n{}", cut.join("\n"), &last[..end]));
            assert_eq!(status, Some(0), "{lines} {end}: {play}");
            let word = "the recording ends here without a word: its host was killed or goes on, or the system took no more of it\n";
            assert!(play.contains(word), "{lines} {end}: {play}");
        }
    }
}

/// What a play goes by is in the recording: it is the same in another folder, where the
/// rules have the names that they had.
#[test]
fn a_recording_is_played_in_another_folder() {
    let folder = Folder::new("moved");
    fs::create_dir(folder.0.join("here")).expect("a folder");
    fs::create_dir(folder.0.join("there")).expect("a folder");
    folder.file("here/names.cotl", "fn said(name) = f\"for {name}\"\n");
    let rules = r#"place serve lines go

use "names.cotl" as names

on go { out.print f"{names.said(event.line)} in {script.dir}" }
"#;
    folder.file("here/rules.cotl", rules);
    let ended = folder.serves(&["here/rules.cotl", "--", "echo", "one"]);
    assert_eq!(text(&ended.stderr), "");
    let said = text(&ended.stdout);
    assert!(
        said.starts_with("for one in ") && said.ends_with("/here\n"),
        "{said}"
    );
    for name in ["rules.cotl", "names.cotl"] {
        fs::rename(
            folder.0.join("here").join(name),
            folder.0.join("there").join(name),
        )
        .expect("the file");
    }
    let (status, play) = folder.plays(&["--events", "made.jsonl", "there/rules.cotl"]);
    assert_eq!(status, Some(0), "{play}");
    assert_eq!(printed(&play), said);
    // A used file that is another is found as well as one that was named.
    folder.file("there/names.cotl", "fn said(name) = f\"of {name}\"\n");
    let (status, play) = folder.plays(&["--events", "made.jsonl", "there/rules.cotl"]);
    assert_eq!(status, Some(0), "{play}");
    assert_eq!(printed(&play), said.replace("for one", "of one"));
}

/// The words of the option, and a file that cannot be made.
#[test]
fn what_cannot_be_recorded_is_told_before_the_source_starts() {
    let folder = Folder::new("words");
    folder.file(
        "rules.cotl",
        "place serve lines go\n\non go { out.print \"x\" }\n",
    );
    let ended = folder.serves(&["--dry-run", "rules.cotl", "--", "touch", "started"]);
    assert_eq!(ended.status.code(), Some(2));
    assert!(
        text(&ended.stderr).contains("one of --record and --dry-run is given"),
        "{}",
        text(&ended.stderr)
    );
    let words = [
        "serve",
        "--record",
        "none/made.jsonl",
        "rules.cotl",
        "--",
        "touch",
        "started",
    ];
    let ended = folder.tool(&words).ended();
    assert_eq!(ended.status.code(), Some(2));
    assert!(
        text(&ended.stderr).contains("none/made.jsonl"),
        "{}",
        text(&ended.stderr)
    );
    assert!(!folder.0.join("started").exists());
}

const GUARD: &str = r#"{"pack": "guard", "version": 3,
 "actions": [{"name": "note.add", "main": "text", "effect": ["writes"], "gives": {"type": "integer"},
   "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}],
 "events": [{"name": "tool.use", "within": 5, "asked_for": {"type": "string"},
   "fields": {"type": "object", "properties": {"since": {"type": "string", "format": "date-time"}}},
   "answers": [{"name": "deny", "main": "text",
     "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}, {"name": "allow"}],
   "combine": ["deny", "allow"]}, {"name": "tick"}]}"#;

/// A source that speaks the protocol: events with times and with what the rules ask for,
/// one whose answer nobody awaits, calls that the source ends, one that fails, and one that
/// it never ends.
#[test]
fn a_source_that_speaks_is_recorded_with_its_answers() {
    let folder = Folder::new("speaks");
    folder.file("guard.json", GUARD);
    folder.file(
        "rules.cotl",
        r#"place serve pack "guard.json"

on tool.use "sh" {
  note.add f"since {event.since}" as count else { return deny(failed.message) }
  if count == 1 { return allow() }
  return deny("more than one")
}

on tool.use { out.print f"{event.since} {kind(event.since)}" }
"#,
    );
    let source = r#"echo '{"kind": "hello", "protocol": 0, "pack": "guard", "version": 3}'
read watches
event() { echo "{\"kind\": \"event\"$1, \"name\": \"tool.use\", \"watches\": $2, \"fields\": {\"since\": \"2026-12-29T00:00:00+01:00\"}}"; }
event ', "event": 1' "[1, 2]"; read call; echo '{"kind": "done", "call": 1, "gives": 1}'; read answer
event ', "event": 2' "[1]"; read call; echo '{"kind": "done", "call": 2, "gives": 2}'; read answer
event ', "event": 3' "[1, 2]"; read call; echo '{"kind": "failed", "call": 3, "code": "full", "message": "no room"}'; read answer
event '' "[2]"
event ', "event": 4' "[1]"; read call
"#;
    folder.file("source.sh", source);
    let ended = folder.serves(&["rules.cotl", "--", "sh", "source.sh"]);
    assert_eq!(ended.status.code(), Some(0));
    let told = text(&ended.stderr);
    assert!(
        told.contains("has no `event` by which it could be answered") && told.lines().count() == 1,
        "{told}"
    );
    let (status, play) = folder.plays(&["--events", "made.jsonl", "rules.cotl"]);
    assert_eq!(status, Some(0), "{play}");
    assert_eq!(printed(&play), text(&ended.stdout), "{play}");
    assert_eq!(text(&ended.stdout).lines().count(), 3);
    let answers = play
        .lines()
        .filter_map(|line| line.split_once(": tool.use is answered with "));
    let answers: Vec<&str> = answers.map(|(_, answer)| answer).collect();
    assert_eq!(
        answers,
        [
            r#"{answer: "allow"}"#,
            r#"{answer: "deny", text: "more than one"}"#,
            r#"{answer: "deny", text: "no room"}"#,
            r#"{answer: "deny", text: "the output of the source ended before it said what became of the call"}"#,
        ]
    );
    // An event is for the rules whose watches the source named, and one that nobody can
    // answer is awaited by no one.
    let made = folder.read("made.jsonl");
    let count = |of: &str| made.matches(of).count();
    assert_eq!(
        (
            count(r#""asks": ["sh", null]"#),
            count(r#""asks": ["sh"]"#),
            count(r#""awaited": false"#)
        ),
        (2, 2, 1)
    );
}

/// What a host was given may look like a word of a recording, and may be more than the pack
/// says of it. A play gives it as it was: it is not read a second time, nor held to the pack.
#[test]
fn what_looks_like_a_word_of_a_recording_is_played_as_it_was() {
    let folder = Folder::new("looks");
    folder.file(
        "desk.json",
        r#"{"pack": "desk", "version": 1,
 "events": [{"name": "desk.came",
   "fields": {"type": "object", "properties": {"said": {}}}}],
 "actions": [{"name": "desk.look", "main": "at", "effect": ["reads"],
   "params": {"type": "object", "properties": {"at": {}}}, "gives": {"type": "string"}}]}"#,
    );
    folder.file(
        "rules.cotl",
        r#"place serve pack "desk.json"

on desk.came {
  out.print f"{json.text(event.said)} {json.text(event.more ?? 0)}"
  desk.look event.said as seen
  out.print json.text(seen)
}
"#,
    );
    let source = r#"echo '{"kind": "hello", "protocol": 0, "pack": "desk", "version": 1}'
read watches
echo '{"kind": "event", "name": "desk.came", "watches": [1], "fields": {"said": {"$bytes": "no"}, "more": {"$time": "/w=="}}}'
read call; echo '{"kind": "done", "call": 1, "gives": {"$record": {"$bytes": "/w=="}}}'
"#;
    folder.file("source.sh", source);
    let ended = folder.serves(&["rules.cotl", "--", "sh", "source.sh"]);
    let said = text(&ended.stdout);
    assert_eq!(ended.status.code(), Some(0), "{}", text(&ended.stderr));
    assert!(
        said.contains(r#"{"$record": {"$bytes": "/w=="}}"#),
        "{said}"
    );
    let (status, play) = folder.plays(&["--events", "made.jsonl", "rules.cotl"]);
    assert_eq!(status, Some(0), "{play}");
    assert_eq!(printed(&play), said, "{play}");
}

/// A play knows by its number which of the events that wait for an answer was cancelled.
#[test]
fn a_cancel_is_recorded_and_played() {
    let folder = Folder::new("cancels");
    folder.file("guard.json", GUARD);
    folder.file(
        "rules.cotl",
        r#"place serve pack "guard.json"

on tool.use mode parallel 8 {
  defer { out.print f"over {event.since}" }
  note.add f"{event.since}" as count
  out.print f"{count} for {event.since}"
  return allow()
}

on tick { note.add "tick" }
"#,
    );
    let source = r#"echo '{"kind": "hello", "protocol": 0, "pack": "guard", "version": 3}'
read watches
event() { echo "{\"kind\": \"event\", \"event\": $1, \"name\": \"tool.use\", \"fields\": {\"since\": \"2026-12-29T00:00:0$2+01:00\"}}"; read call; }
event '"one"' 1
event 7 2
event '"one"' 3
echo '{"kind": "cancel", "event": "one"}'; read answer
echo '{"kind": "cancel", "event": "two"}'
echo '{"kind": "cancel", "event": 7}'; read answer
echo '{"kind": "done", "call": 3, "gives": 3}'; read answer
echo '{"kind": "cancel", "event": "one"}'
echo '{"kind": "event", "event": "one", "name": "tick"}'; read call; echo '{"kind": "done", "call": 4, "gives": 4}'
event '"one"' 4
echo '{"kind": "cancel", "event": "one"}'; read answer
"#;
    folder.file("source.sh", source);
    let ended = folder.serves(&["rules.cotl", "--", "sh", "source.sh"]);
    assert_eq!(text(&ended.stderr), "");
    assert_eq!(ended.status.code(), Some(0));
    let said = text(&ended.stdout);
    assert_eq!(
        said.lines().filter(|line| line.starts_with("over")).count(),
        4
    );
    assert_eq!(
        said.lines().filter(|line| line.contains(" for ")).count(),
        1
    );
    let made = records(&folder.read("made.jsonl"));
    let numbers = |name: &str| -> Vec<i64> {
        let of = made.iter().filter_map(|line| line.get_str(name));
        of.map(|number| match number {
            Value::Int(number) => *number,
            other => panic!("{other:?}"),
        })
        .collect()
    };
    assert_eq!(numbers("number"), [1, 2, 3, 4]);
    // The source called two of them alike, and the one that waited longer was meant. A cancel
    // of an event that waits for no answer is in no line.
    assert_eq!(numbers("cancel"), [1, 2, 4]);
    let (status, play) = folder.plays(&["--events", "made.jsonl", "rules.cotl"]);
    assert_eq!(status, Some(0), "{play}");
    assert_eq!(printed(&play), said, "{play}");
    let count = |of: &str| play.lines().filter(|line| line.ends_with(of)).count();
    assert_eq!(count(": tool.use needs no answer any more"), 3);
    assert_eq!(count(": tool.use is answered by no rule"), 3);
    assert_eq!(count(r#": tool.use is answered with {answer: "allow"}"#), 1);
}

/// A source that calls events alike and cancels them one after another, where a rule answers
/// each and where it passes the later one over: every cancel is played for its own event.
#[test]
fn cancels_of_events_that_are_called_alike_are_played_each_for_its_own() {
    for (mode, cancels) in [("parallel 8", vec![1, 2]), ("single", vec![1])] {
        let folder = Folder::new(&format!("alike-{}", cancels.len()));
        folder.file("guard.json", GUARD);
        folder.file(
            "rules.cotl",
            &format!(
                r#"place serve pack "guard.json"

on tool.use mode {mode} {{
  defer {{ out.print f"over {{event.since}}" }}
  note.add f"{{event.since}}"
  return allow()
}}
"#
            ),
        );
        // Each event has a call or an answer, and each cancel an answer.
        let source = r#"echo '{"kind": "hello", "protocol": 0, "pack": "guard", "version": 3}'
read watches
event() { echo "{\"kind\": \"event\", \"event\": \"s1\", \"name\": \"tool.use\", \"fields\": {\"since\": \"2026-12-29T00:00:0$1+01:00\"}}"; read said; }
event 1
event 2
for of in $1; do echo '{"kind": "cancel", "event": "s1"}'; read answer; done
"#;
        folder.file("source.sh", source);
        let each = cancels.iter().map(ToString::to_string);
        let each = each.collect::<Vec<_>>().join(" ");
        let ended = folder.serves(&["rules.cotl", "--", "sh", "source.sh", &each]);
        assert_eq!(text(&ended.stderr), "", "{mode}");
        let said = text(&ended.stdout);
        assert_eq!(said.lines().count(), cancels.len(), "{mode}: {said}");
        let made = records(&folder.read("made.jsonl"));
        let numbers = made.iter().filter_map(|line| match line.get_str("cancel") {
            Some(Value::Int(number)) => Some(*number),
            _ => None,
        });
        assert_eq!(numbers.collect::<Vec<_>>(), cancels, "{mode}");
        let (status, play) = folder.plays(&["--events", "made.jsonl", "rules.cotl"]);
        assert_eq!(status, Some(0), "{mode}: {play}");
        assert_eq!(printed(&play), said, "{mode}: {play}");
        let count = |of: &str| play.lines().filter(|line| line.ends_with(of)).count();
        assert_eq!(
            count(": tool.use needs no answer any more"),
            cancels.len(),
            "{mode}: {play}"
        );
    }
}

/// The recording of a host with one event, of which the line is repeated, and with that a row
/// of events of one moment.
fn records_many_at_once(folder: &Folder, rules: &str, events: usize) {
    folder.file("rules.cotl", rules);
    let ended = folder.serves(&["rules.cotl", "--", "echo", "a"]);
    assert_eq!(ended.status.code(), Some(0));
    let made = folder.read("made.jsonl");
    let event = made.lines().find(|line| line.contains(r#""event": "go""#));
    let event = format!("{}\n", event.expect("the event"));
    folder.file("made.jsonl", &made.replace(&event, &event.repeat(events)));
}

/// A recording of many events of one moment is played in time in proportion to its lines.
#[test]
fn a_recording_of_one_long_moment_is_played_in_time() {
    const EVENTS: usize = 150_000;
    let folder = Folder::new("one-moment");
    let rules = "place serve lines go\non go when event.line == \"b\" { out.print \"b\" }\n";
    records_many_at_once(&folder, rules, EVENTS);
    let (status, play, worked) = folder.works(&["--events", "made.jsonl", "rules.cotl"]);
    let end = &play[play.len().saturating_sub(400)..];
    assert_eq!(status, Some(0), "{end}");
    let events = play.lines().filter(|line| line.contains(": go ")).count();
    assert_eq!(events, EVENTS, "{end}");
    // Each line looked through all that follow it before: ten thousand million steps.
    assert!(worked < 25.0, "{worked}");
}

/// The play of a recording to the rules that made it ends once nobody reads what it says:
/// these would compute for minutes.
#[test]
fn a_play_of_a_recording_ends_once_nobody_reads_it() {
    let folder = Folder::new("unread");
    let rules =
        "place serve lines go\non go { let n = 0\n for i in range(100000) { set n += i } }\n";
    records_many_at_once(&folder, rules, 20_000);
    let words = ["try", "--events", "made.jsonl", "rules.cotl"];
    let mut play = folder.tool(&words).stdout(Stdio::piped()).started();
    let mut first = String::new();
    let mut said = BufReader::new(play.stdout.take().expect("its output"));
    said.read_line(&mut first).expect("a line");
    assert!(first.contains("go"), "{first}");
    drop(said);
    assert_eq!(play.status().code(), Some(0));
}

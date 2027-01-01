//! `cotl try --events`: a row of events that is played to the rules of files by a clock of
//! its own (RFC 0019, "Events played by their times").

use std::fs;
use std::io::{BufRead as _, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

mod common;

use common::Starts;

/// A folder of one test, which is removed when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let at = common::temp_dir().join(format!("cotl-play-{}-{name}", std::process::id()));
        fs::create_dir(&at).expect("a folder of its own");
        Self(at)
    }

    fn file(&self, name: &str, text: &str) {
        fs::write(self.0.join(name), text).expect("a file");
    }

    fn command(&self, words: &[&str]) -> Command {
        let mut command = common::command(env!("CARGO_BIN_EXE_cotl"));
        command
            .arg("try")
            .args(words)
            .current_dir(&self.0)
            .env("SECRET", "of this machine");
        command
    }

    fn tries(&self, words: &[&str]) -> Output {
        self.command(words).ended()
    }

    /// The lines of a play that comes to its end with this status.
    fn plays(&self, status: i32, words: &[&str]) -> String {
        let ended = self.tries(words);
        let (said, wrong) = (text(&ended.stdout), text(&ended.stderr));
        assert_eq!(wrong, "", "{words:?}");
        assert_eq!(ended.status.code(), Some(status), "{words:?}: {said}");
        said
    }

    /// What is said on the standard error of words that do not go together.
    fn refuses(&self, words: &[&str]) -> String {
        let ended = self.tries(words);
        assert_eq!(ended.status.code(), Some(2), "{words:?}");
        assert_eq!(text(&ended.stdout), "", "{words:?}");
        text(&ended.stderr)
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

/// The blocks of a page from a heading to the next one of its level.
fn blocks_of(page: &str, heading: &str) -> Vec<(String, String)> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs")
        .join(page);
    let page = fs::read_to_string(path).expect("the page");
    let from = page
        .split_once(&format!("{heading}\n"))
        .expect("the heading")
        .1;
    let mut blocks = Vec::new();
    let mut open: Option<(String, String)> = None;
    for line in from.lines() {
        match (&mut open, line.strip_prefix("```")) {
            (Some(_), Some(_)) => blocks.extend(open.take()),
            (Some((_, text)), None) => {
                text.push_str(line);
                text.push('\n');
            }
            (None, Some(kind)) => open = Some((kind.to_owned(), String::new())),
            (None, None) if line.starts_with('#') => break,
            (None, None) => {}
        }
    }
    blocks
}

/// The example of each page that has it: the file, the row, and what is printed.
#[test]
fn the_example_of_the_pages_is_played_as_they_say() {
    for (page, heading) in [
        ("en/reference/cli.md", "## Events played by their times"),
        ("zh/reference/cli.md", "## 按时间播放一组事件"),
        (
            "en/rfcs/0019-cotl-serve-a-host-for-rules.md",
            "#### Events played by their times",
        ),
        (
            "zh/rfcs/0019-cotl-serve-a-host-for-rules.md",
            "#### 按时间播放一组事件",
        ),
    ] {
        let blocks = blocks_of(page, heading);
        let kinds: Vec<&str> = blocks.iter().map(|(kind, _)| &**kind).collect();
        assert_eq!(kinds, ["cotl file=hall.cotl", "json", "text"], "{page}");
        let folder = Folder::new(&page.replace(['/', '.'], "-"));
        folder.file("hall.cotl", &blocks[0].1);
        folder.file("hall.jsonl", &blocks[1].1);
        let said = folder.plays(0, &["--events", "hall.jsonl", "hall.cotl"]);
        assert_eq!(said, blocks[2].1, "{page}");
    }
}

const DOOR: &str = r#"place serve lines door

keep opened = 0

# Counts, and says how often.
on door when event.open and env("HOME") != "" {
  set opened += 1
  proc.run ["say", text(opened)]
}

on door mode queue 1 {
  wait 10s
}

on door mode parallel 2 {
  wait 25s
}

on door {
  wait until file.exists("ok") up to 1m
}

on door held 5s when file.exists("ok") {
  defer { proc.run ["bye"] }
  wait until clock.now >= time.parse("2026-01-01T00:01:00Z") up to 10m
  fail "enough"
}

on clock.tick 20s {
  proc.read ["date"] as date
  out.print f"{date} {clock.now}"
}
"#;

const DOORS: &str = r#"{"at": 0, "facts": {"env(\"HOME\")": "/home/a"}}
{"at": 0, "action": "proc.read", "gives": "today"}
{"at": 1.5, "event": "door", "fields": {"open": true}}
{"at": 2, "event": "door", "fields": {"open": false}}

{"at": "3s", "event": "door", "fields": {"open": true}}
{"at": "4s", "facts": {"file.exists": true}}
{"at": "4s", "event": "door", "fields": {"open": true}}
{"at": "22s", "action": "proc.read", "fails": {"code": "exit", "message": "it ended with 1"}}
{"at": "65s"}
"#;

/// Every `mode`, a condition with what it read, kept values, waits for a time and for a
/// value, `held`, the clock, a call that fails, and a run that fails.
#[test]
fn each_thing_is_told_with_its_time() {
    let folder = Folder::new("door");
    folder.file("door.cotl", DOOR);
    folder.file("doors.jsonl", DOORS);
    let said = folder.plays(1, &["--events", "doors.jsonl", "door.cotl"]);
    let expected = r#"0s: env("HOME") = "/home/a"
1500ms: door {open: true}
1500ms: door.cotl:6: run 1 begins
1500ms: door.cotl: keeps opened = 1
1500ms: door.cotl:8: proc.run ["say", "1"]
1500ms: door.cotl:6: run 1 has ended: done
1500ms: door.cotl:11: run 2 begins
1500ms: door.cotl:15: run 3 begins
1500ms: door.cotl:19: run 4 begins
1500ms: door.cotl:23: not set off: when file.exists("ok"), with file.exists("ok") = false
2s: door {open: false}
2s: door.cotl:6: not set off: when event.open and env("HOME") != ""
2s: door.cotl:11: the event waits for the end of run 2
2s: door.cotl:15: run 5 begins
2s: door.cotl:19: not set off: run 4 goes on
2s: door.cotl:23: not set off: when file.exists("ok"), with file.exists("ok") = false
3s: door {open: true}
3s: door.cotl:6: run 6 begins
3s: door.cotl: keeps opened = 2
3s: door.cotl:8: proc.run ["say", "2"]
3s: door.cotl:6: run 6 has ended: done
3s: door.cotl:11: not set off: 1 event waits, and `mode queue 1` lets no more
3s: door.cotl:15: not set off: the runs 3, 5 go on, and `mode parallel 2` lets no more
3s: door.cotl:19: not set off: run 4 goes on
3s: door.cotl:23: not set off: when file.exists("ok"), with file.exists("ok") = false
4s: file.exists = true
4s: door.cotl:19: run 4 has ended: done
4s: door {open: true}
4s: door.cotl:6: run 7 begins
4s: door.cotl: keeps opened = 3
4s: door.cotl:8: proc.run ["say", "3"]
4s: door.cotl:6: run 7 has ended: done
4s: door.cotl:11: not set off: 1 event waits, and `mode queue 1` lets no more
4s: door.cotl:15: not set off: the runs 3, 5 go on, and `mode parallel 2` lets no more
4s: door.cotl:19: run 8 begins
4s: door.cotl:19: run 8 has ended: done
4s: door.cotl:23: run 9 begins
11500ms: door.cotl:11: run 2 has ended: done
11500ms: door.cotl:11: run 10 begins, for the event of 2s
20s: door.cotl:29: run 11 begins
20s: door.cotl:30: proc.read ["date"]
20s: door.cotl:31: out.print "today 2026-01-01T00:00:20Z"
20s: door.cotl:29: run 11 has ended: done
21500ms: door.cotl:11: run 10 has ended: done
26500ms: door.cotl:15: run 3 has ended: done
27s: door.cotl:15: run 5 has ended: done
40s: door.cotl:29: run 12 begins
40s: door.cotl:30: proc.read ["date"]
40s: door.cotl:29: run 12 has ended: failed at door.cotl:30: exit: it ended with 1
1m: door.cotl:29: run 13 begins
1m: door.cotl:30: proc.read ["date"]
1m: door.cotl:29: run 13 has ended: failed at door.cotl:30: exit: it ended with 1
1m: door.cotl:24: proc.run ["bye"]
1m: door.cotl:23: run 9 has ended: failed at door.cotl:26: failed: enough
65s: a condition used at most 8 of 10,000,000 units
65s: a run used at most 11 of 10,000,000 units, 2 of 10,000 calls
"#;
    assert_eq!(said, expected);

    // The same row once more gives the same, and as JSON each thing has a line too.
    let again = folder.plays(1, &["--events", "doors.jsonl", "door.cotl"]);
    assert_eq!(again, said);
    let json = folder.plays(1, &["--json", "--events", "doors.jsonl", "door.cotl"]);
    // What the conditions and the runs used at most is in its one last line.
    assert_eq!(json.lines().count() + 1, said.lines().count());
    let mut before = 0.0;
    for line in json.lines() {
        let read = cotl_core::Record::from_json(line, cotl_core::Limits::default());
        let read = read.unwrap_or_else(|why| panic!("{line}: {why}"));
        let at = match read.get_str("at").expect("a time") {
            cotl_core::Value::Int(at) => *at as f64,
            cotl_core::Value::Num(at) => at.get(),
            other => panic!("{other:?}"),
        };
        assert!(at >= before, "{line}");
        before = at;
    }
    for line in [
        r#"{"kind": "facts", "at": 0, "facts": {"env(\"HOME\")": "/home/a"}}"#,
        r#"{"kind": "event", "at": 1.5, "event": "door", "fields": {"open": true}, "events_line": 3}"#,
        r#"{"kind": "begins", "at": 1.5, "file": "door.cotl", "line": 6, "run": 1, "events_line": 3}"#,
        r#"{"kind": "keeps", "at": 1.5, "file": "door.cotl", "name": "opened", "value": 1}"#,
        r#"{"kind": "call", "at": 1.5, "run": 1, "do": "proc.run", "with": {"command": ["say", "1"]}, "file": "door.cotl", "line": 8}"#,
        r#"{"kind": "ended", "at": 1.5, "file": "door.cotl", "line": 6, "run": 1, "ended": "done"}"#,
        r#"{"kind": "not_set_off", "at": 1.5, "file": "door.cotl", "line": 23, "why": "condition", "when": "file.exists(\"ok\")", "read": {"file.exists(\"ok\")": false}, "events_line": 3}"#,
        r#"{"kind": "not_set_off", "at": 2, "file": "door.cotl", "line": 11, "why": "waits", "runs": [2], "events_line": 4}"#,
        r#"{"kind": "not_set_off", "at": 3, "file": "door.cotl", "line": 11, "why": "full", "runs": [2], "events_line": 6}"#,
        r#"{"kind": "not_set_off", "at": 3, "file": "door.cotl", "line": 15, "why": "parallel", "runs": [3, 5], "events_line": 6}"#,
        r#"{"kind": "not_set_off", "at": 3, "file": "door.cotl", "line": 19, "why": "goes_on", "runs": [4], "events_line": 6}"#,
        r#"{"kind": "begins", "at": 11.5, "file": "door.cotl", "line": 11, "run": 10, "events_line": 4}"#,
        r#"{"kind": "begins", "at": 20, "file": "door.cotl", "line": 29, "run": 11}"#,
        r#"{"kind": "call", "at": 60, "run": 9, "do": "proc.run", "with": {"command": ["bye"]}, "file": "door.cotl", "line": 24, "deferred": true}"#,
        r#"{"kind": "ended", "at": 60, "file": "door.cotl", "line": 23, "run": 9, "ended": "failed", "code": "failed", "message": "enough", "by": "script", "failed_at": {"file": "door.cotl", "line": 26}}"#,
        r#"{"kind": "summary", "at": 65, "runs": 13, "calls": 8, "failed": 3, "units": 11, "condition_units": 8}"#,
    ] {
        assert!(
            json.lines().any(|of| of == line),
            "{line}\nis not in\n{json}"
        );
    }
}

const ASK: &str = r#"{"pack": "ask", "version": 0,
 "events": [
  {"name": "ask.tool", "description": "A tool is to be used.",
   "asked_for": {"type": "string", "description": "The tool."},
   "fields": {"type": "object", "properties": {"tool": {"type": "string"}, "since": {"type": "string", "format": "date-time"}},
    "required": ["tool"], "additionalProperties": false},
   "answers": [{"name": "allow"}, {"name": "deny", "main": "reason",
    "params": {"type": "object", "properties": {"reason": {"type": "string"}}, "required": ["reason"], "additionalProperties": false}}],
   "combine": ["deny", "allow"], "within": 5},
  {"name": "ask.done", "description": "A tool was used.", "asked_for": {"type": "string", "description": "The tool."}},
  {"name": "ask.plain", "description": "Takes nothing."}],
 "actions": [{"name": "ask.person", "description": "Asks.", "main": "question", "effect": ["writes"],
  "params": {"type": "object", "properties": {"question": {"type": "string"}}, "required": ["question"]},
  "gives": {"type": "string", "enum": ["yes", "no"]}}]}
"#;

const TOOLS: &str = r#"# Rules for tools.

on ask.tool "sh" {
  ask.person f"May {event.tool} run?" as said
  if said == "yes" { return allow() }
  return deny("not now")
}

on ask.tool {
  if event.tool == "rm" { return deny("never") }
}

on ask.done "sh" { out.print f"done at {clock.now}" }
"#;

fn tools(name: &str) -> Folder {
    let folder = Folder::new(name);
    folder.file("ask.json", ASK);
    folder.file("tools.cotl", TOOLS);
    folder
}

const AT_ASK: [&str; 4] = ["--place", "serve", "--pack", "ask.json"];

/// What a rule asks an event for, an answer that takes its time and one that comes too late,
/// a call that is redefined while one goes on, and the start of the play.
#[test]
fn an_event_that_takes_an_answer_has_it_in_time() {
    let folder = tools("answers");
    folder.file(
        "row.jsonl",
        r#"{"at": 0, "action": "ask.person", "takes": "2s", "gives": "no", "start": "2026-12-01T08:00:00+08:00"}
{"at": 1, "event": "ask.tool", "asked": "sh", "fields": {"tool": "sh", "since": "2026-12-01T00:00:00Z"}}
{"at": 2, "event": "ask.tool", "asked": "rm", "fields": {"tool": "rm"}}
{"at": 2, "action": "ask.person", "takes": "20s", "gives": "yes"}
{"at": 3, "event": "ask.tool", "fields": {"tool": "ls"}}
{"at": 5, "event": "ask.tool", "asked": "sh", "fields": {"tool": "sh"}}
{"at": 6, "event": "ask.done", "asked": "sh"}
{"at": 15}
"#,
    );
    let mut words = AT_ASK.to_vec();
    words.extend(["--events", "row.jsonl", "tools.cotl"]);
    let said = folder.plays(0, &words);
    let expected = r#"1s: ask.tool "sh" {tool: "sh", since: time.parse("2026-12-01T00:00:00Z")}
1s: tools.cotl:3: run 1 begins
1s: tools.cotl:4: ask.person "May sh run?"
1s: tools.cotl:9: run 2 begins
1s: tools.cotl:9: run 2 has ended: done
2s: ask.tool "rm" {tool: "rm"}
2s: tools.cotl:9: run 3 begins
2s: tools.cotl:9: run 3 has ended: done
2s: ask.tool is answered with {answer: "deny", reason: "never"}
3s: tools.cotl:3: run 1 has ended: done
3s: ask.tool is answered with {answer: "deny", reason: "not now"}
3s: ask.tool {tool: "ls"}
3s: tools.cotl:9: run 4 begins
3s: tools.cotl:9: run 4 has ended: done
3s: ask.tool is answered by no rule
5s: ask.tool "sh" {tool: "sh"}
5s: tools.cotl:3: run 5 begins
5s: tools.cotl:4: ask.person "May sh run?"
5s: tools.cotl:9: run 6 begins
5s: tools.cotl:9: run 6 has ended: done
6s: ask.done "sh"
6s: tools.cotl:13: run 7 begins
6s: tools.cotl:13: out.print "done at 2026-12-01T00:00:06Z"
6s: tools.cotl:13: run 7 has ended: done
10s: ask.tool is answered by no rule (1 late)
15s: tools.cotl:3: run 5 goes on, and waits for ask.person, until 25s
15s: a run used at most 16 of 10,000,000 units, 1 of 10,000 calls
"#;
    assert_eq!(said, expected);
    words.push("--json");
    let json = folder.plays(0, &words);
    for line in [
        r#"{"kind": "answer", "at": 2, "event": "ask.tool", "answer": {"answer": "deny", "reason": "never"}, "events_line": 3}"#,
        r#"{"kind": "answer", "at": 10, "event": "ask.tool", "answer": null, "late": 1, "events_line": 6}"#,
        r#"{"kind": "goes_on", "at": 15, "file": "tools.cotl", "line": 3, "run": 5, "waits": [{"for": "call", "do": "ask.person", "until": 25}]}"#,
        r#"{"kind": "summary", "at": 15, "runs": 7, "calls": 3, "failed": 0, "units": 16}"#,
    ] {
        assert!(
            json.lines().any(|of| of == line),
            "{line}\nis not in\n{json}"
        );
    }
}

/// Every mistake of a row is told with its line, and nothing is played.
#[test]
fn what_is_wrong_with_a_line_is_told_before_anything_is_played() {
    let folder = tools("wrong");
    let lines = [
        ("[1]", "a line is an object of JSON"),
        (
            r#"{"at": 0, "start": "2026-12-01T08:00:00Z"}"#,
            "`start` stands in the first line",
        ),
        (
            r#"{"event": "ask.tool"}"#,
            "a line says in `at` when it counts",
        ),
        (
            r#"{"at": "1h30m"}"#,
            "`at` is a duration, as \"90s\", or a number of seconds, and not less than nothing",
        ),
        (
            r#"{"at": -1}"#,
            "`at` is a duration, as \"90s\", or a number of seconds, and not less than nothing",
        ),
        (
            r#"{"at": 1e30}"#,
            "`at` is a duration, as \"90s\", or a number of seconds, and not less than nothing",
        ),
        (
            r#"{"at": 9000000000000}"#,
            "`at` is past the end of the year 9999",
        ),
        (
            r#"{"at": 5, "evnt": "x"}"#,
            "a line has no field `evnt`\n    nearest: event",
        ),
        (r#"{"at": 5}"#, ""),
        (
            r#"{"at": 4}"#,
            "a line before this one counts at 5s, and this one earlier",
        ),
        (
            r#"{"at": 5, "event": "ask.tol"}"#,
            "the place `serve` has no event `ask.tol`\n    nearest: ask.tool",
        ),
        (
            r#"{"at": 5, "event": "clock.tick"}"#,
            "`clock.tick` comes by the clock of the play, as the rules ask for it",
        ),
        (
            r#"{"at": 5, "event": "ask.tool", "fields": {}}"#,
            "`ask.tool` needs the field `tool`",
        ),
        (
            r#"{"at": 5, "event": "ask.tool", "fields": {"tool": 5}}"#,
            "`tool` of `ask.tool` takes a text, and this is an int",
        ),
        (
            r#"{"at": 5, "event": "ask.tool", "fields": {"tool": "sh", "x": 5}}"#,
            "`ask.tool` has no field `x`",
        ),
        (
            r#"{"at": 5, "event": "ask.tool", "fields": {"tool": "sh"}, "asked": 5}"#,
            "`asked` takes a text, and this is an int",
        ),
        (
            r#"{"at": 5, "event": "ask.plain", "asked": 5}"#,
            "no rule asks `ask.plain` for anything",
        ),
        (
            r#"{"at": 5, "event": "ask.plain", "facts": {}}"#,
            "a line is about one thing, and this one has both `event` and `facts`",
        ),
        (r#"{"at": 5, "takes": 5}"#, "`takes` stands beside `action`"),
        (
            r#"{"at": 5, "action": "ask.persn"}"#,
            "the place `serve` has no action `ask.persn`\n    nearest: ask.person",
        ),
        (
            r#"{"at": 5, "action": "ask.person", "gives": "maybe"}"#,
            "`gives` is one of the values that its schema names, and this is none of them",
        ),
        (
            r#"{"at": 5, "action": "ask.person", "gives": "yes", "fails": {"code": "x", "message": "y"}}"#,
            "a call has one of `gives` and `fails`",
        ),
        (
            r#"{"at": 5, "action": "ask.person", "fails": {"message": "y"}}"#,
            "`fails` is an object with a `code`, a word in small letters, and a `message`",
        ),
        (
            r#"{"at": 5, "facts": {"env(HOME)": "x"}}"#,
            "`env(HOME)` is no use of a fact, as `env(\"HOME\")` is",
        ),
        (
            r#"{"at": 5, "facts": {"env(\"HOME\")": 5}}"#,
            "the fact `env` takes a text or none, and this is an int",
        ),
        (
            r#"{"at": 5, "facts": {"clock.now": 5}}"#,
            "`clock.now` is the time of the play, which begins at the `start` of the first line",
        ),
        (
            r#"{"at": 5, "facts": {"envv": "x"}}"#,
            "the place `serve` has no fact `envv`\n    nearest: env",
        ),
        (
            r#"{"at": 5, "facts": ["env"]}"#,
            "`facts` is an object: each fact, and its value",
        ),
        (
            r#"{"at": 5, "facts": {"proc.lines": "x"}}"#,
            "`proc.lines` is a stream, and what it gives is a list",
        ),
        (
            r#"{"at": 5, "facts": {"proc.lines": ["x", 5]}}"#,
            "the fact `proc.lines` takes a text or none, and this is an int",
        ),
        (
            r#"{"at": 5, "late": 6}"#,
            "`late` is no longer than the time that is over by then",
        ),
        (
            r#"{"at": 5, "ended": "ask.persn"}"#,
            "the place `serve` has no action `ask.persn`\n    nearest: ask.person",
        ),
        (
            r#"{"at": 5, "ended": 7}"#,
            "no line above this one has the call 7",
        ),
        (
            r#"{"at": 5, "call": 7}"#,
            "a line with `call` says in `action` what was called",
        ),
        (
            r#"{"at": 5, "call": 7, "action": "ask.person", "with": {"question": "a"}}"#,
            "",
        ),
        (
            r#"{"at": 5, "call": 7, "action": "ask.person"}"#,
            "the call 7 stands in line 35 already",
        ),
        (
            r#"{"at": 5, "ended": 7, "gives": "maybe"}"#,
            "`gives` is one of the values that its schema names, and this is none of them",
        ),
        (r#"{"at": 5, "ended": 7, "gives": "yes"}"#, ""),
        (
            r#"{"at": 5, "given_up": 7}"#,
            "a line above this one says what became of the call 7",
        ),
        (
            r#"{"at": 5, "given_up": "ask.person"}"#,
            "`given_up` is a number from 1",
        ),
        (
            r#"{"at": 5, "stream": 1, "fact": "env"}"#,
            "the fact `env` is no stream",
        ),
        (
            r#"{"at": 5, "stream": 1, "with": []}"#,
            "a line with `stream` says in `fact` what was opened",
        ),
        (
            r#"{"at": 5, "element": "a", "of": "file.exists"}"#,
            "the fact `file.exists` is no stream",
        ),
        (
            r#"{"at": 5, "element": "a"}"#,
            "a line with `element` says in `of` of which stream it is",
        ),
        (r#"{"at": 5, "of": 1}"#, "`of` stands beside `element`"),
        (
            r#"{"at": 5, "stream": 1, "fact": "proc.lines", "with": [{"pid": 7}]}"#,
            "",
        ),
        (
            r#"{"at": 5, "element": 5, "of": 1}"#,
            "`element` takes a text or none, and this is an int",
        ),
        (r#"{"at": 5, "no_more": 1}"#, ""),
        (
            r#"{"at": 5, "element": "a", "of": 1}"#,
            "the stream 1 has ended above this line",
        ),
        (
            r#"{"at": 5, "no_more": 2}"#,
            "no line above this one has the stream 2",
        ),
        (
            r#"{"at": 5, "clock": 5}"#,
            "`clock` is a time with its zone, as \"2026-03-01T08:00:00+01:00\"",
        ),
        (
            r#"{"at": 5, "zone": "UTC"}"#,
            "`zone` is the number of seconds that the zone is ahead of UTC, as 3600, and less than a day",
        ),
        (
            r#"{"at": 5, "from": "2026-12-29T00:00:00Z"}"#,
            "`from` stands beside `zone`",
        ),
        (
            r#"{"at": 5, "end": "now"}"#,
            "`end` is \"as_they_wait\", \"with_defer\" or \"at_once\"",
        ),
        (
            r#"{"at": 5, "over": "now"}"#,
            "`over` is \"host\" or \"limit\"",
        ),
        (
            r#"{"at": 5, "event": "ask.plain", "awaited": 1}"#,
            "`awaited` is true or false",
        ),
        (
            r#"{"at": 5, "event": "ask.done", "asks": "sh"}"#,
            "`asks` is a list of what rules ask the event for",
        ),
        (
            r#"{"at": 5, "event": "ask.done", "asks": ["sh"], "asked": "sh"}"#,
            "a line has one of `asked` and `asks`",
        ),
        (
            r#"{"at": 5, "facts": {"env": "x"}, "told": 1}"#,
            "`told` is true or false",
        ),
        (
            r#"{"at": 5, "facts": {"env": {"$fails": {"code": "Not"}}}}"#,
            "`$fails` is an object with a `code`, a word in small letters, and a `message`",
        ),
        (
            r#"{"at": 5, "recording": 1}"#,
            "`recording` stands in the first line",
        ),
        (
            r#"{"at": 5, "cotl": "0.1.1"}"#,
            "`cotl` stands beside `recording`",
        ),
        (
            r#"{"at": 5, "event": "ask.plain", "number": 0}"#,
            "`number` is a number from 1",
        ),
        (
            r#"{"at": 5, "event": "ask.tool", "fields": {"tool": "ls"}, "number": 7}"#,
            "",
        ),
        (
            r#"{"at": 5, "event": "ask.plain", "number": 7}"#,
            "the event 7 stands in line 64 already",
        ),
        (r#"{"at": 5, "event": "ask.plain", "number": 8}"#, ""),
        (
            r#"{"at": 5, "number": 9}"#,
            "`number` stands beside `event`",
        ),
        (
            r#"{"at": 5, "cancel": "ask.tool"}"#,
            "`cancel` is a number from 1",
        ),
        (
            r#"{"at": 5, "cancel": 9}"#,
            "no line above this one has the event 9",
        ),
        (
            r#"{"at": 5, "cancel": 8}"#,
            "the event 8, in line 66, awaits no answer",
        ),
        (
            r#"{"at": 5"#,
            "the text is no JSON: `,` or `}` was expected (at byte 8)",
        ),
    ];
    let row: String = lines.iter().map(|(line, _)| format!("{line}\n")).collect();
    folder.file("row.jsonl", &row);
    let expected: String = (1..)
        .zip(lines)
        .filter(|(_, (_, wrong))| !wrong.is_empty())
        .map(|(number, (_, wrong))| format!("row.jsonl:{number}: error: {wrong}\n"))
        .collect();
    let mut words = AT_ASK.to_vec();
    words.extend(["--events", "row.jsonl", "tools.cotl"]);
    assert_eq!(folder.plays(2, &words), expected);

    // What only the rules say: each that hears this event asks it for something.
    folder.file("row.jsonl", "{\"at\": 5, \"event\": \"ask.done\"}\n");
    let why = "each rule on `ask.done` asks it for something, and this line has no `asked`";
    let said = folder.plays(2, &words);
    assert_eq!(said, format!("row.jsonl:1: error: {why}\n"));
    words.push("--json");
    let line = format!(
        "{{\"kind\": \"finding\", \"file\": \"row.jsonl\", \"line\": 1, \"level\": \"error\", \"message\": \"{why}\"}}\n{{\"kind\": \"summary\", \"errors\": 1}}\n"
    );
    assert_eq!(folder.plays(2, &words), line);
}

/// A run at the end of the row is left as it is: it is told with what it waits for, and its
/// deferred steps are not done.
#[test]
fn the_runs_that_go_on_at_the_end_are_told_with_what_they_wait_for() {
    let folder = Folder::new("left");
    folder.file(
        "left.cotl",
        "place serve lines go\n\non go { defer { proc.run [\"last\"] }\n  wait 1h }\non go { wait until env(\"X\") == \"y\" up to 90s }\non go { proc.run [\"slow\"] }\n",
    );
    folder.file(
        "row.jsonl",
        "{\"at\": 0, \"action\": \"proc.run\", \"takes\": \"1h\"}\n{\"at\": 1, \"event\": \"go\"}\n{\"at\": 2.5}\n",
    );
    let words = ["--events", "row.jsonl", "left.cotl"];
    let said = folder.plays(0, &words);
    let end = "2500ms: left.cotl:3: run 1 goes on, and waits until 3601s\n2500ms: left.cotl:5: run 2 goes on, and waits for its value, until 91s at the latest\n2500ms: left.cotl:6: run 3 goes on, and waits for proc.run, until 3601s\n2500ms: a run used at most 4 of 10,000,000 units, 1 of 10,000 calls\n";
    assert!(said.ends_with(end), "{said}");
    assert!(!said.contains("last"), "{said}");
    let json = folder.plays(0, &["--json", "--events", "row.jsonl", "left.cotl"]);
    for waits in [
        r#""run": 1, "waits": [{"for": "time", "until": 3601}]}"#,
        r#""run": 2, "waits": [{"for": "value", "until": 91}]}"#,
        r#""run": 3, "waits": [{"for": "call", "do": "proc.run", "until": 3601}]}"#,
    ] {
        assert!(json.contains(waits), "{waits}\nis not in\n{json}");
    }
}

/// The calls of a run are counted anew each time that `every` has its steps done again, and
/// its units after each wait: what is told is the most that either came to, in any run. Here
/// each turn takes longer than the time between two, so nothing is waited for in between.
#[test]
fn a_play_ends_with_the_most_that_a_run_counted() {
    let folder = Folder::new("counted");
    folder.file(
        "counted.cotl",
        "place serve lines go\n\nkeep rounds = 0\n\non go every 10s when event.line == \"rounds\" and rounds < 3 {\n  set rounds += 1\n  for i in range(4 - rounds) { out.print i }\n  proc.run [\"long\"]\n}\non go when event.line == \"waits\" { for i in range(100) { let x = i }\n  wait 1h }\n",
    );
    folder.file(
        "row.jsonl",
        "{\"at\": 0, \"action\": \"proc.run\", \"takes\": \"15s\"}\n{\"at\": 0, \"event\": \"go\", \"fields\": {\"line\": \"rounds\"}}\n{\"at\": \"1m\", \"event\": \"go\", \"fields\": {\"line\": \"waits\"}}\n{\"at\": \"2m\"}\n",
    );
    let said = folder.plays(0, &["--events", "row.jsonl", "counted.cotl"]);
    assert_eq!(said.matches("out.print").count(), 6, "{said}");
    // The units of the conditions are beside those of the runs, and on a line of their own.
    let last = "2m: a condition used at most 9 of 10,000,000 units\n2m: a run used at most 306 of 10,000,000 units, 4 of 10,000 calls\n";
    assert!(said.ends_with(last), "{said}");
    let json = folder.plays(0, &["--json", "--events", "row.jsonl", "counted.cotl"]);
    assert!(
        json.ends_with("\"units\": 306, \"condition_units\": 9}\n"),
        "{json}"
    );
    // With no time between two turns the units go on, and the calls are counted anew alone.
    folder.file(
        "at-once.cotl",
        "place serve lines go\n\nkeep rounds = 0\n\non go every 0s when rounds < 3 {\n  set rounds += 1\n  for i in range(4 - rounds) { out.print i }\n}\n",
    );
    folder.file("go.jsonl", "{\"at\": 0, \"event\": \"go\"}\n{\"at\": 1}\n");
    let said = folder.plays(0, &["--events", "go.jsonl", "at-once.cotl"]);
    assert_eq!(said.matches("out.print").count(), 6, "{said}");
    assert!(said.ends_with(" units, 3 of 10,000 calls\n"), "{said}");
}

/// The `when` of a rule has the same limit as a run, and its own line: also where it set no
/// rule off. One that passes the limit has used the limit, as a run has, by an event alone and
/// by a row of them. A play that came to no `when` says nothing of one.
#[test]
fn a_play_ends_with_the_most_that_a_condition_counted() {
    let folder = Folder::new("looked");
    folder.file(
        "place.json",
        r#"{"place": "serve", "level": 2, "packs": ["out"], "only": ["out.*"], "keeps": false, "units": 1000, "calls": 5}"#,
    );
    let rules = "place \"place.json\" lines go\n\non go when len([n for n in range(int(event.line))]) < 0 { out.print 1 }\n";
    folder.file("looked.cotl", rules);
    let row = |lines: &[&str]| {
        let mut row = String::new();
        for (at, line) in lines.iter().enumerate() {
            row += &format!(
                "{{\"at\": {at}, \"event\": \"go\", \"fields\": {{\"line\": \"{line}\"}}}}\n"
            );
        }
        folder.file("row.jsonl", &row);
    };
    let said = |words: &[&str]| text(&folder.tries(words).stdout);
    let words = ["--events", "row.jsonl", "looked.cotl"];
    let in_json = ["--json", "--events", "row.jsonl", "looked.cotl"];
    row(&["100", "1", "10"]);
    let play = said(&words);
    let units = play
        .rsplit_once("2s: a condition used at most ")
        .and_then(|(_, most)| most.strip_suffix(" of 1,000 units\n"))
        .unwrap_or_else(|| panic!("{play}"));
    assert!((200..400).contains(&units.parse().unwrap()), "{play}");
    let summary = format!("\"units\": 0, \"condition_units\": {units}}}\n");
    assert!(said(&in_json).ends_with(&summary), "{}", said(&in_json));

    // Past the limit.
    row(&["1", "900"]);
    let limit = "1s: a condition used at most 1,000 of 1,000 units\n";
    assert!(said(&words).ends_with(limit), "{}", said(&words));
    let alone = said(&["looked.cotl:3", "--event", r#"{"line": "900"}"#]);
    assert!(
        alone.contains("its condition fails with limit: "),
        "{alone}"
    );
    assert!(alone.ends_with("\nused 1,000 of 1,000 units\n"), "{alone}");

    // The least condition there is counts something too, and so is told.
    row(&[""]);
    folder.file(
        "looked.cotl",
        "place \"place.json\" lines go\n\non go when true { out.print 1 }\n",
    );
    let play = said(&words);
    assert!(play.contains("0s: a condition used at most "), "{play}");
    assert!(!play.contains("used at most 0 "), "{play}");
    folder.file("looked.cotl", rules);

    // No event came to a rule that has a `when`, and then to one that has none.
    folder.file("row.jsonl", "{\"at\": 1}\n");
    assert!(!said(&words).contains("used at most"), "{}", said(&words));
    row(&["1"]);
    folder.file(
        "looked.cotl",
        "place \"place.json\" lines go\n\non go { out.print 1 }\n",
    );
    let play = said(&words);
    assert!(play.contains("0s: a run used at most "), "{play}");
    assert!(!play.contains("a condition used"), "{play}");
    let json = said(&in_json);
    assert!(!json.contains("condition_units"), "{json}");
}

/// Whoever asked goes away, while a rule asks a person for them; and the rules that gave no
/// judgement are told beside the answer.
#[test]
fn an_event_may_be_cancelled() {
    let folder = tools("cancelled");
    // One question at a time: a second one that comes while a person is asked is passed over.
    let one = TOOLS.replacen(
        "on ask.tool \"sh\" {",
        "on ask.tool \"sh\" mode single {",
        1,
    );
    folder.file("tools.cotl", &one);
    folder.file(
        "row.jsonl",
        r#"{"at": 0, "action": "ask.person", "takes": "3s", "gives": "yes"}
{"at": 1, "event": "ask.tool", "number": 1, "asked": "sh", "fields": {"tool": "sh"}}
{"at": 2, "event": "ask.tool", "number": 2, "asked": "sh", "fields": {"tool": "sh"}}
{"at": 2, "cancel": 1}
{"at": 3, "cancel": 2}
{"at": 4, "event": "ask.tool", "number": 3, "asked": "sh", "fields": {"tool": "sh"}}
{"at": 9}
"#,
    );
    let mut words = AT_ASK.to_vec();
    words.extend(["--events", "row.jsonl", "tools.cotl"]);
    let expected = r#"1s: ask.tool "sh" {tool: "sh"}
1s: tools.cotl:3: run 1 begins
1s: tools.cotl:4: ask.person "May sh run?"
1s: tools.cotl:9: run 2 begins
1s: tools.cotl:9: run 2 has ended: done
2s: ask.tool "sh" {tool: "sh"}
2s: tools.cotl:3: not set off: run 1 goes on
2s: tools.cotl:9: run 3 begins
2s: tools.cotl:9: run 3 has ended: done
2s: ask.tool is answered by no rule (1 busy)
2s: ask.tool needs no answer any more
2s: ask.tool is answered by no rule
2s: tools.cotl:4: run 1 waits no longer for ask.person
2s: tools.cotl:3: run 1 has ended: stopped
3s: line 5 is passed over: the event waits for no answer any more
4s: ask.tool "sh" {tool: "sh"}
4s: tools.cotl:3: run 4 begins
4s: tools.cotl:4: ask.person "May sh run?"
4s: tools.cotl:9: run 5 begins
4s: tools.cotl:9: run 5 has ended: done
7s: tools.cotl:3: run 4 has ended: done
7s: ask.tool is answered with {answer: "allow"}
9s: a run used at most 14 of 10,000,000 units, 1 of 10,000 calls
"#;
    assert_eq!(folder.plays(0, &words), expected);
    words.push("--json");
    let json = folder.plays(0, &words);
    let of = json.lines().filter(|line| {
        line.contains(r#""kind": "cancel""#) || line.contains(r#""kind": "answer""#)
    });
    assert_eq!(
        of.collect::<Vec<_>>(),
        [
            r#"{"kind": "answer", "at": 2, "event": "ask.tool", "answer": null, "busy": 1, "events_line": 3}"#,
            r#"{"kind": "cancel", "at": 2, "event": "ask.tool", "events_line": 2}"#,
            r#"{"kind": "answer", "at": 2, "event": "ask.tool", "answer": null, "events_line": 2}"#,
            r#"{"kind": "answer", "at": 7, "event": "ask.tool", "answer": {"answer": "allow"}, "events_line": 6}"#,
        ]
    );
}

/// What the row says of a fact goes before `--assume`, what is said of a use before what is
/// said of the name, and what nothing says is empty: nothing of the machine is read.
#[test]
fn a_fact_is_what_the_row_says_and_never_what_the_machine_has() {
    let folder = Folder::new("facts");
    folder.file(
        "facts.cotl",
        "place serve lines go\n\non go {\n  let secret = json.text(env(\"SECRET\"))\n  let here = file.exists(\"facts.cotl\")\n  out.print f\"{secret} {env(\"A\") ?? \"-\"} {env(\"B\") ?? \"-\"} {here}\"\n}\n",
    );
    folder.file(
        "row.jsonl",
        r#"{"at": 0, "event": "go"}
{"at": 1, "facts": {"env": "all", "env(\"A\")": "a"}}
{"at": 1, "event": "go"}
{"at": 2, "facts": {"env": null, "file.exists(\"facts.cotl\")": true}}
{"at": 2, "event": "go"}
"#,
    );
    let words = [
        "--events",
        "row.jsonl",
        "--assume",
        "env(\"B\")='b'",
        "facts.cotl",
    ];
    let said = folder.plays(0, &words);
    let printed: Vec<&str> = said
        .lines()
        .filter(|line| line.contains("out.print"))
        .collect();
    assert_eq!(
        printed,
        [
            r#"0s: facts.cotl:6: out.print "null - b false""#,
            r#"1s: facts.cotl:6: out.print "\"all\" a b false""#,
            r#"2s: facts.cotl:6: out.print "null a b true""#,
        ]
    );
}

/// The files of one play are read at one place, whoever says it.
#[test]
fn the_files_of_a_play_are_read_at_one_place() {
    let folder = Folder::new("places");
    let rule = "on go { out.print \"x\" }\n";
    folder.file("a.cotl", &format!("place serve lines go\n{rule}"));
    folder.file(
        "b.cotl",
        &format!("place serve lines went\n\n{}", rule.replace("go", "went")),
    );
    folder.file("c.cotl", rule);
    folder.file("row.jsonl", "{\"at\": 0, \"event\": \"go\"}\n");
    let refused = |files: &[&str]| {
        let mut words = vec!["--events", "row.jsonl"];
        words.extend(files);
        let said = folder.refuses(&words);
        said.lines().next().expect("a line").to_owned()
    };
    let apart = |one: &str, other: &str| {
        format!(
            "cotl try: {one} and {other} are read at different places, and the events are played at one: --place says it for a file whose first line does not"
        )
    };
    assert_eq!(refused(&["a.cotl", "b.cotl"]), apart("a.cotl", "b.cotl"));
    assert_eq!(refused(&["a.cotl", "c.cotl"]), apart("a.cotl", "c.cotl"));
    assert_eq!(
        refused(&["a.cotl", "./a.cotl"]),
        "cotl try: a.cotl is given twice"
    );
    assert_eq!(
        refused(&[]),
        "cotl try: --events is played to the rules of a FILE"
    );
    assert_eq!(
        refused(&["--event", "{}", "a.cotl"]),
        "cotl try: --event is one event, and --events a file of them"
    );
    assert_eq!(
        refused(&["--assume", "env=1", "a.cotl"]),
        "cotl try: --assume env: the fact `env` takes a text or none, and this is an int"
    );
    assert_eq!(
        refused(&["--assume", "envv=1", "a.cotl"]),
        "cotl try: --assume envv: the place `serve` has no fact `envv`"
    );
    let words = [
        "--events",
        "row.jsonl",
        "--place",
        "serve",
        "--lines",
        "go",
        "c.cotl",
        "a.cotl",
    ];
    let said = folder.plays(0, &words);
    // The rules of the files stand in the order of the command line.
    let begun: Vec<&str> = said
        .lines()
        .filter(|line| line.contains("begins"))
        .collect();
    assert_eq!(
        begun,
        ["0s: c.cotl:1: run 1 begins", "0s: a.cotl:2: run 2 begins"]
    );

    // A file with an error is told as `cotl try` tells it, and nothing is played.
    folder.file("bad.cotl", "place serve lines go\non go { out.prnt 1 }\n");
    let said = folder.plays(2, &["--events", "row.jsonl", "a.cotl", "bad.cotl"]);
    assert!(
        said.starts_with("bad.cotl:2:9: error no_action: "),
        "{said}"
    );
    let said = folder.plays(2, &["--json", "--events", "row.jsonl", "bad.cotl"]);
    assert!(
        said.ends_with("\n{\"kind\": \"summary\", \"errors\": 1}\n"),
        "{said}"
    );
}

/// A wait of years is no wait, and a run that never ends ends at the limit of its units.
#[test]
fn a_play_waits_for_nothing_and_comes_to_its_end() {
    let folder = Folder::new("long");
    folder.file(
        "long.cotl",
        "place serve lines go\nkeep n = 0\n\non go { wait 100000h\n  out.print clock.now }\non clock.tick 1h { set n += 1 }\non go { proc.run [\"x\"]\n  for i in range(20000) { proc.run [\"y\"] } }\n",
    );
    folder.file(
        "row.jsonl",
        "{\"at\": 0, \"event\": \"go\"}\n{\"at\": \"100000h\"}\n",
    );
    let said = folder.plays(1, &["--events", "row.jsonl", "long.cotl"]);
    assert!(
        said.contains("100000h: long.cotl:5: out.print time.parse(\"2037-05-29T16:00:00Z\")\n"),
        "{}",
        said.lines().last().unwrap_or_default()
    );
    assert!(said.contains(" long.cotl: keeps n = 100000\n"));
    assert!(said.contains(" has ended: failed at long.cotl:8: limit: "));
}

/// A play that nobody reads any more ends, and does not go on through all of its time.
#[test]
fn a_play_ends_once_nobody_reads_it() {
    let folder = Folder::new("unread");
    folder.file(
        "ticks.cotl",
        "place serve lines go\nkeep n = 0\non clock.tick 1s { set n += 1 }\non go { for i in range(100000) { proc.run [\"x\"] } }\n",
    );
    for (row, text) in [
        (
            "time.jsonl",
            "{\"at\": 0, \"event\": \"go\"}\n{\"at\": \"100000h\"}\n".to_owned(),
        ),
        (
            "lines.jsonl",
            "{\"at\": 0, \"event\": \"go\"}\n".repeat(50_000),
        ),
    ] {
        folder.file(row, &text);
        let mut play = folder
            .command(&["--events", row, "ticks.cotl"])
            .stdout(Stdio::piped())
            .started();
        let mut first = String::new();
        let mut said = BufReader::new(play.stdout.take().expect("its output"));
        said.read_line(&mut first).expect("a line");
        assert!(first.contains("go"), "{first}");
        drop(said);
        assert_eq!(play.status().code(), Some(0), "{row}");
    }
}

/// A stream gives the elements that the row says of it, each time anew, and then ends.
#[test]
fn a_stream_gives_what_the_row_says_of_it() {
    let folder = Folder::new("stream");
    folder.file(
        "place.json",
        r#"{"place": "serve", "level": 3, "packs": ["clock", "env", "file", "proc", "out"], "only": ["clock.*", "proc.*", "out.*"], "keeps": false}"#,
    );
    folder.file(
        "stream.cotl",
        "on go {\n  for line in proc.lines({pid: 7}) {\n    if line == \"stop\" { break }\n    out.print line\n    wait 1s\n  }\n  out.print \"over\"\n}\n",
    );
    folder.file(
        "row.jsonl",
        r#"{"at": 0, "facts": {"proc.lines": ["a", "b", "stop", "c"]}}
{"at": 0, "event": "go"}
{"at": 5, "facts": {"proc.lines({pid: 7})": ["d"]}}
{"at": 5, "event": "go"}
{"at": 9, "facts": {"proc.lines({pid: 7})": []}}
{"at": 9, "event": "go"}
{"at": 10}
"#,
    );
    let words = [
        "--place",
        "place.json",
        "--lines",
        "go",
        "--events",
        "row.jsonl",
        "stream.cotl",
    ];
    let said = folder.plays(0, &words);
    let printed = said.lines().filter_map(|line| {
        let (at, rest) = line.split_once(": stream.cotl:")?;
        Some((at, rest.split_once("out.print \"")?.1.trim_end_matches('"')))
    });
    let printed: Vec<(&str, &str)> = printed.collect();
    assert_eq!(
        printed,
        [
            ("0s", "a"),
            ("1s", "b"),
            ("2s", "over"),
            ("5s", "d"),
            ("6s", "over"),
            ("9s", "over")
        ]
    );
}

/// The list of what a condition read has a bound, and how often it read more is told.
#[test]
fn what_a_condition_read_past_the_bound_of_the_list_is_counted() {
    let folder = Folder::new("bound");
    folder.file(
        "many.cotl",
        "place serve lines go\n\non go when any n in range(1200) where env(f\"V{n}\") == \"x\" { out.print \"x\" }\n",
    );
    folder.file("row.jsonl", "{\"at\": 0, \"event\": \"go\"}\n");
    let said = folder.plays(0, &["--events", "row.jsonl", "many.cotl"]);
    assert!(
        said.contains(", env(\"V999\") = none, and 200 more\n"),
        "{}",
        &said[said.len() - 99..]
    );
    let json = folder.plays(0, &["--json", "--events", "row.jsonl", "many.cotl"]);
    assert!(json.contains("\"env(\\\"V999\\\")\": null}, \"more\": 200, "));
}

const LINES: &str = r#"place serve lines door

on door mode parallel 4 when event.line == "calls" {
  defer { proc.run ["tidy"] }
  proc.read ["ask", "a"] as a
  proc.read ["ask", "b"] as b
  out.print f"{a} {b} {clock.now}"
}

on door when event.line == "waits" {
  wait until file.exists("ok") up to 1m
  out.print f"{env("HOME") ?? "none"} {clock.now}"
}

on clock.tick 1h { out.print f"tick {clock.now}" }

on clock.at "08:00" { out.print f"eight {clock.now}" }

on door when event.line == "stays" {
  defer { proc.run ["bye"] }
  proc.run ["long"]
}
"#;

/// The lines that a recording has beside the others, written by hand: calls that end where
/// a line says so, facts of which the rules are not told, a clock and a zone that are set,
/// a host that comes late, and its end.
#[test]
fn a_line_may_say_what_becomes_of_the_host_and_its_calls() {
    let folder = Folder::new("lines");
    folder.file("lines.cotl", LINES);
    folder.file(
        "row.jsonl",
        r#"{"at": 0, "start": "2026-12-29T00:00:00Z", "zone": 3600, "action": "proc.run", "takes": "2h"}
{"at": 1, "event": "door", "fields": {"line": "calls"}}
{"at": 2, "event": "door", "fields": {"line": "calls"}}
{"at": 3, "ended": "proc.read", "gives": "first"}
{"at": 4, "ended": "proc.read", "with": {"command": ["ask", "a"]}, "gives": "second"}
{"at": 5, "ended": "proc.read", "fails": {"code": "exit", "message": "it ended with 1"}}
{"at": 6, "ended": "proc.read", "gives": "third"}
{"at": 7, "ended": "proc.read", "gives": "nobody"}
{"at": 10, "event": "door", "fields": {"line": "waits"}}
{"at": 11, "facts": {"file.exists(\"ok\")": true, "env(\"HOME\")": {"$fails": {"code": "not_there", "message": "no such name"}}}, "told": false}
{"at": 12, "zone": 7200}
{"at": 13, "clock": "2026-12-29T05:00:00Z"}
{"at": "9h", "late": "8h"}
{"at": "9h", "event": "door", "fields": {"line": "stays"}}
{"at": "9h", "end": "with_defer"}
{"at": "9h", "event": "door", "fields": {"line": "stays"}}
{"at": "10h", "end": "at_once"}
"#,
    );
    let said = folder.plays(1, &["--events", "row.jsonl", "lines.cotl"]);
    let told: Vec<&str> = said
        .lines()
        .filter(|line| !line.contains("not set off: when"))
        .collect();
    let expected = r#"1s: door {line: "calls"}
1s: lines.cotl:3: run 1 begins
1s: lines.cotl:5: proc.read ["ask", "a"]
2s: door {line: "calls"}
2s: lines.cotl:3: run 2 begins
2s: lines.cotl:5: proc.read ["ask", "a"]
3s: lines.cotl:6: proc.read ["ask", "b"]
4s: lines.cotl:6: proc.read ["ask", "b"]
5s: lines.cotl:4: proc.run ["tidy"]
6s: lines.cotl:7: out.print "second third 2026-12-29T01:00:06+01:00"
6s: lines.cotl:4: proc.run ["tidy"]
7s: line 8 is passed over: no such call of `proc.read` goes on
10s: door {line: "waits"}
10s: lines.cotl:10: run 3 begins
11s: file.exists("ok") = true, env("HOME") fails: not_there: no such name
12s: the zone is 2h ahead of UTC
13s: the clock shows time.parse("2026-12-29T05:00:00Z")
70s: lines.cotl:12: out.print "none 2026-12-29T07:00:57+02:00"
70s: lines.cotl:10: run 3 has ended: done
9h: lines.cotl:15: run 4 begins
9h: lines.cotl:15: out.print "tick 2026-12-29T15:59:47+02:00"
9h: lines.cotl:15: run 4 has ended: done
9h: lines.cotl:17: run 5 begins
9h: lines.cotl:17: out.print "eight 2026-12-29T15:59:47+02:00"
9h: lines.cotl:17: run 5 has ended: done
9h: lines.cotl:3: run 1 has ended: failed at lines.cotl:6: exit: it ended with 1
9h: lines.cotl:3: run 2 has ended: done
9h: door {line: "stays"}
9h: lines.cotl:19: run 6 begins
9h: lines.cotl:21: proc.run ["long"]
9h: the host ends, with the deferred steps of the runs
9h: lines.cotl:21: run 6 waits no longer for proc.run
9h: lines.cotl:20: proc.run ["bye"]
9h: door {line: "stays"}
9h: line 16 is passed over: the host takes no more events
10h: the host ends, and waits for no deferred step any longer
10h: lines.cotl:20: run 6 waits no longer for proc.run
10h: lines.cotl:19: run 6 has ended: stopped
10h: a condition used at most 7 of 10,000,000 units
10h: a run used at most 21 of 10,000,000 units, 4 of 10,000 calls
"#;
    assert_eq!(told.join("\n") + "\n", expected);
    let json = folder.plays(1, &["--json", "--events", "row.jsonl", "lines.cotl"]);
    for line in [
        r#"{"kind": "passed_over", "at": 7, "events_line": 8, "why": "no such call of `proc.read` goes on"}"#,
        r#"{"kind": "facts", "at": 11, "facts": {"file.exists(\"ok\")": true, "env(\"HOME\")": {"$fails": {"code": "not_there", "message": "no such name", "by": "host"}}}, "told": false}"#,
        r#"{"kind": "zone", "at": 12, "zone": 7200}"#,
        r#"{"kind": "clock", "at": 13, "clock": "2026-12-29T05:00:00Z"}"#,
        r#"{"kind": "end", "at": 32400, "end": "with_defer"}"#,
        r#"{"kind": "end", "at": 36000, "end": "at_once"}"#,
    ] {
        assert!(
            json.lines().any(|of| of == line),
            "{line}\nis not in\n{json}"
        );
    }
}

/// A stream gives what lines of the row say of it: by its number where a line names it, and
/// by the name of its fact, the one that was opened first.
#[test]
fn a_line_may_have_an_element_of_a_stream() {
    let folder = Folder::new("elements");
    folder.file(
        "place.json",
        r#"{"place": "serve", "level": 3, "packs": ["clock", "proc", "out"], "only": ["clock.*", "proc.*", "out.*"], "keeps": false}"#,
    );
    folder.file(
        "stream.cotl",
        r#"place "place.json" lines go

on go mode parallel 4 {
  defer { out.print f"tidy {event.pid}" }
  for line in proc.lines({pid: event.pid}) { out.print f"{event.pid} {line}" }
  proc.run ["after", text(event.pid)]
}
"#,
    );
    folder.file(
        "row.jsonl",
        r#"{"at": 0, "event": "go", "fields": {"pid": 1}}
{"at": 0, "stream": 4, "fact": "proc.lines", "with": [{"pid": 1}]}
{"at": 1, "element": "a", "of": 4}
{"at": 3, "no_more": 4}
{"at": 3, "call": 9, "action": "proc.run", "with": {"command": ["after", "1"]}}
{"at": 5, "ended": 9, "gives": {"exit_status": 0}}
{"at": 10, "event": "go", "fields": {"pid": 2}}
{"at": 11, "event": "go", "fields": {"pid": 3}}
{"at": 12, "element": "b", "of": "proc.lines"}
{"at": 13, "no_more": "proc.lines", "fails": {"code": "read", "message": "gone"}}
{"at": 14, "element": "c", "of": "proc.lines"}
{"at": 15, "no_more": "proc.lines"}
{"at": 16, "element": "d", "of": "proc.lines"}
{"at": 20, "end": "as_they_wait"}
"#,
    );
    let said = folder.plays(1, &["--events", "row.jsonl", "stream.cotl"]);
    let expected = r#"0s: go {pid: 1}
0s: stream.cotl:3: run 1 begins
1s: stream.cotl:5: out.print "1 a"
3s: stream.cotl:6: proc.run ["after", "1"]
5s: stream.cotl:4: out.print "tidy 1"
5s: stream.cotl:3: run 1 has ended: done
10s: go {pid: 2}
10s: stream.cotl:3: run 2 begins
11s: go {pid: 3}
11s: stream.cotl:3: run 3 begins
12s: stream.cotl:5: out.print "2 b"
13s: stream.cotl:4: out.print "tidy 2"
13s: stream.cotl:3: run 2 has ended: failed at stream.cotl:5: read: gone
14s: stream.cotl:5: out.print "3 c"
15s: stream.cotl:6: proc.run ["after", "3"]
15s: stream.cotl:4: out.print "tidy 3"
15s: stream.cotl:3: run 3 has ended: done
16s: line 13 is passed over: no stream of `proc.lines` is open
20s: no more events come, and each run goes on to its end or to a wait
20s: a run used at most 25 units, 3 calls
"#;
    assert_eq!(said, expected);
}

/// An event may be for the rules that ask for one of a list, and be awaited by no one.
#[test]
fn an_event_may_be_for_the_rules_that_ask_for_one_of_a_list() {
    let folder = tools("asks");
    folder.file(
        "row.jsonl",
        r#"{"at": 1, "event": "ask.done", "asks": ["sh", "rm"]}
{"at": 2, "event": "ask.done", "asks": ["rm", null]}
{"at": 3, "event": "ask.tool", "asks": ["sh"], "fields": {"tool": "rm"}, "awaited": false}
{"at": 4, "event": "ask.tool", "asks": [null], "fields": {"tool": "rm"}, "awaited": false}
{"at": 5, "event": "ask.tool", "asks": [null], "fields": {"tool": "rm"}}
"#,
    );
    let mut words = AT_ASK.to_vec();
    words.extend(["--events", "row.jsonl", "tools.cotl"]);
    let said = folder.plays(0, &words);
    let expected = r#"1s: ask.done ["sh", "rm"]
1s: tools.cotl:13: run 1 begins
1s: tools.cotl:13: out.print "done at 2026-01-01T00:00:01Z"
1s: tools.cotl:13: run 1 has ended: done
2s: ask.done ["rm", none]
3s: ask.tool ["sh"] {tool: "rm"}
3s: tools.cotl:3: run 2 begins
3s: tools.cotl:4: ask.person "May rm run?"
3s: tools.cotl:3: run 2 has ended: done
4s: ask.tool [none] {tool: "rm"}
4s: tools.cotl:9: run 3 begins
4s: tools.cotl:9: run 3 has ended: done
5s: ask.tool [none] {tool: "rm"}
5s: tools.cotl:9: run 4 begins
5s: tools.cotl:9: run 4 has ended: done
5s: ask.tool is answered with {answer: "deny", reason: "never"}
5s: a run used at most 13 of 10,000,000 units, 1 of 10,000 calls
"#;
    assert_eq!(said, expected);
}

/// The pack of a camera, whose events, answers and calls have bytes.
const CAMERA: &str = r#"{"pack": "cam", "version": 0,
 "events": [{"name": "cam.seen",
   "fields": {"type": "object", "properties": {"data": {"type": "string", "contentEncoding": "base64"}, "note": {"type": "string"}}},
   "answers": [{"name": "keep", "main": "head",
    "params": {"type": "object", "properties": {"head": {"type": "string", "contentEncoding": "base64"}}}}]}],
 "actions": [{"name": "cam.show", "main": "picture", "effect": ["writes"],
  "params": {"type": "object", "properties": {"picture": {"type": "string", "contentEncoding": "base64"}, "of": {"type": "object"}}},
  "gives": {"type": "string", "contentEncoding": "base64"}}]}
"#;

/// Bytes stand in a line as the source writes them, in base64, or marked as what they are.
#[test]
fn bytes_are_played_and_told_as_bytes() {
    let folder = Folder::new("bytes");
    folder.file("cam.json", CAMERA);
    folder.file(
        "cam.cotl",
        "on cam.seen {\n  cam.show event.data of={\"$bytes\": \"no\"} as shown\n  return keep(shown + x\"00\")\n}\n",
    );
    folder.file(
        "row.jsonl",
        r#"{"at": 0, "action": "cam.show", "gives": "+/8="}
{"at": 1, "event": "cam.seen", "fields": {"data": "iVBORw=="}}
{"at": 2, "event": "cam.seen", "fields": {"data": {"$bytes": "AQI="}}}
{"at": 2, "action": "cam.show", "gives": {"$bytes": ""}}
{"at": 3, "event": "cam.seen", "fields": {"data": "AA=="}}
"#,
    );
    let mut words = vec!["--place", "serve", "--pack", "cam.json"];
    words.extend(["--events", "row.jsonl", "cam.cotl"]);
    let said = folder.plays(0, &words);
    for line in [
        "1s: cam.seen {data: x\"89504e47\"}",
        "1s: cam.seen is answered with {answer: \"keep\", head: x\"fbff00\"}",
        "2s: cam.seen {data: x\"0102\"}",
        "3s: cam.seen is answered with {answer: \"keep\", head: x\"00\"}",
    ] {
        assert!(
            said.lines().any(|of| of == line),
            "{line}\nis not in\n{said}"
        );
    }
    words.push("--json");
    let json = folder.plays(0, &words);
    // What the tool writes marks them, and so is no record of a file taken for them.
    for part in [
        r#""with": {"picture": {"$bytes": "iVBORw=="}, "of": {"$record": [["$bytes", "no"]]}}"#,
        r#""answer": {"answer": "keep", "head": {"$bytes": "+/8A"}}"#,
    ] {
        assert!(json.contains(part), "{part}\nis not in\n{json}");
    }
    words.pop();

    // What is none is an error of its line, before anything is played.
    for (line, why) in [
        (
            r#"{"at": 1, "event": "cam.seen", "fields": {"data": "iVBORw"}}"#,
            "`data` is a text that is no base64, and the pack says that it is bytes",
        ),
        (
            r#"{"at": 1, "event": "cam.seen", "fields": {"data": {"$bytes": "?"}}}"#,
            "`$bytes` is bytes in base64",
        ),
        (
            r#"{"at": 1, "event": "cam.seen", "fields": {"data": "", "note": {"$bytes": ""}}}"#,
            "takes a text, and this is bytes",
        ),
        (
            r#"{"at": 1, "action": "cam.show", "gives": 5}"#,
            "what came is an int, and the pack says that it is bytes",
        ),
    ] {
        folder.file("row.jsonl", &format!("{line}\n"));
        let said = folder.plays(2, &words);
        assert!(said.contains(why), "{line}\n{said}");
    }
}

/// The event that a rule is tried with has its bytes in base64, as the source sends them.
#[test]
fn a_rule_is_tried_with_an_event_that_has_bytes() {
    let folder = Folder::new("bytes-one");
    folder.file("cam.json", CAMERA);
    folder.file("cam.cotl", "on cam.seen {\n  cam.show event.data\n}\n");
    let tries = |event: &str| {
        let mut words = vec!["--place", "serve", "--pack", "cam.json", "--event", event];
        words.push("cam.cotl:1");
        folder.tries(&words)
    };
    let tried = tries(r#"{"data": "iVBORw=="}"#);
    let said = text(&tried.stdout);
    assert_eq!(text(&tried.stderr), "");
    assert!(said.contains("cam.show x\"89504e47\""), "{said}");
    let refused = tries(r#"{"data": "iVBORw"}"#);
    assert_eq!(refused.status.code(), Some(2));
    let why = "cotl try: --event: `data` is a text that is no base64";
    assert!(
        text(&refused.stderr).contains(why),
        "{}",
        text(&refused.stderr)
    );
}

/// What rules ask an event for stands in a line as the source has it, too.
#[test]
fn a_line_says_in_base64_which_bytes_rules_ask_for() {
    let folder = Folder::new("asked-bytes");
    folder.file(
        "cam.json",
        r#"{"pack": "cam", "version": 0,
 "events": [{"name": "cam.seen", "asked_for": {"type": "string", "contentEncoding": "base64"}}]}
"#,
    );
    folder.file(
        "cam.cotl",
        "on cam.seen x\"ff d8\" { out.print \"seen\" }\n",
    );
    let words = [
        "--place",
        "serve",
        "--pack",
        "cam.json",
        "--events",
        "row.jsonl",
        "cam.cotl",
    ];
    let seen = |line: &str| {
        folder.file("row.jsonl", &format!("{line}\n"));
        folder.plays(0, &words).contains("out.print \"seen\"")
    };
    for (which, is_seen) in [
        (r#""asked": "/9g=""#, true),
        (r#""asked": {"$bytes": "/9g="}"#, true),
        (r#""asked": "AA==""#, false),
        (r#""asks": ["AA==", null, "/9g="]"#, true),
        (r#""asks": ["AA==", null]"#, false),
    ] {
        let line = format!(r#"{{"at": 1, "event": "cam.seen", {which}}}"#);
        assert_eq!(seen(&line), is_seen, "{which}");
    }
    for which in [r#""asked": "/9g""#, r#""asks": ["/9g"]"#] {
        let line = format!(r#"{{"at": 1, "event": "cam.seen", {which}}}"#);
        folder.file("row.jsonl", &format!("{line}\n"));
        let said = folder.plays(2, &words);
        assert!(
            said.contains("is a text that is no base64"),
            "{which}\n{said}"
        );
    }
}

/// What is assumed may be a failure, of a fact and of an action, and of one call of either. A play
/// takes it as one that a line says.
#[test]
fn what_is_assumed_may_fail() {
    let folder = Folder::new("assumed-to-fail");
    folder.file(
        "rules.cotl",
        "place serve lines go\n\non go {\n  let home = env(event.n) ?? \"none\"\n  proc.read [home] retry 1 as who else { out.print f\"{home}: {failed.code} {failed.message}\" }\n}\n",
    );
    folder.file(
        "row.jsonl",
        r#"{"at": 0, "event": "go", "fields": {"n": "A"}}
{"at": 5, "event": "go", "fields": {"n": "B"}}
"#,
    );
    let printed = |assumed: &[&str]| {
        let mut words = vec!["--events", "row.jsonl"];
        for one in assumed {
            words.extend(["--assume", one]);
        }
        words.push("rules.cotl");
        let said = folder.plays(0, &words);
        let of = |what: &str| said.lines().filter(|line| line.contains(what)).count();
        let printed = said
            .lines()
            .filter_map(|line| line.split_once("out.print "))
            .map(|(_, text)| text.to_owned())
            .collect::<Vec<_>>();
        (printed, of("proc.read"))
    };
    let (texts, reads) = printed(&[
        "env(\"A\")=fails {code: \"not_there\"}",
        "env=\"b\"",
        "proc.read=fails \"broken\"",
    ]);
    assert_eq!(texts, ["\"none: failed broken\"", "\"b: failed broken\""]);
    assert!(reads >= 4, "{reads}");
    let (texts, _) = printed(&[
        "env=fails {code: \"not_there\"}",
        "env(\"B\")=\"b\"",
        "proc.read([\"b\"])=fails {code: \"exit\", message: \"3\", final: true}",
        "proc.read=\"x\"",
    ]);
    assert_eq!(texts, ["\"b: exit 3\""]);
    for (assumed, says) in [
        (
            "env=fails {x: 1}",
            "--assume env: a failure has no field `x`",
        ),
        (
            "envv=fails \"x\"",
            "--assume envv: the place `serve` has no fact `envv`",
        ),
        (
            "clock.now=fails \"x\"",
            "--assume clock.now: `clock.now` is the time of the play",
        ),
    ] {
        let wrong = folder.refuses(&["--events", "row.jsonl", "--assume", assumed, "rules.cotl"]);
        assert!(wrong.contains(says), "{wrong}");
    }
}

/// What `--assume` says for a call with its arguments goes before what is said of the name,
/// and behind what a line says of that very use. A play reads nothing of the machine, so a
/// use that nothing is said of has an empty value, and the play goes on.
#[test]
fn what_is_assumed_for_a_call_is_for_the_uses_that_fit() {
    let folder = Folder::new("calls");
    folder.file(
        "rules.cotl",
        "place serve lines go\n\non go {\n  proc.read [\"who\"] folder=event.n as who\n  out.print f\"{env(\"A\")} {env(\"B\")} {json.text(env(\"C\"))} {who}\"\n}\n",
    );
    folder.file(
        "row.jsonl",
        r#"{"at": 0, "event": "go", "fields": {"n": "x"}}
{"at": 1, "facts": {"env": "all", "env(\"A\")": "line"}}
{"at": 1, "event": "go", "fields": {"n": "y"}}
"#,
    );
    let printed = |assumed: &[&str]| {
        let mut words = vec!["--events", "row.jsonl"];
        for one in assumed {
            words.extend(["--assume", one]);
        }
        words.push("rules.cotl");
        let said = folder.plays(0, &words);
        let printed = said.lines().filter(|line| line.contains("out.print"));
        printed
            .map(|line| line.split_once("out.print ").expect("a call").1.to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        printed(&[
            "env(\"A\")=\"a\"",
            "env(\"B\")=\"b\"",
            "proc.read([\"who\"], folder=\"x\")=\"ada\"",
            "proc.read=\"bob\"",
        ]),
        ["\"a b null ada\"", "\"line b \\\"all\\\" bob\""]
    );
    let wrong = folder.refuses(&[
        "--events",
        "row.jsonl",
        "--assume",
        "env(\"A\")=1",
        "--assume",
        "env(name=\"A\")=2",
        "rules.cotl",
    ]);
    assert!(wrong.starts_with("cotl try: --assume"), "{wrong}");
}

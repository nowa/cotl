//! `cotl serve` with a source that gives a pack and speaks the protocol (RFC 0019):
//! `hello` and the watches, events with the answers of the rules and their times,
//! calls of the source's actions, lines that are passed over, and how the source is
//! ended. Each transcript of the RFC is played against the host.

use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

mod common;

use common::{Running, Starts, WITHIN, own_time, running_as};

const RFC_0019: &str = include_str!("../../docs/en/rfcs/0019-cotl-serve-a-host-for-rules.md");

/// A folder of one test, which is removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let folder =
            common::temp_dir().join(format!("cotl-protocol-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("the folder is made");
        Self(folder)
    }

    fn path(&self, name: &str) -> String {
        let path = self.0.join(name);
        path.to_str().expect("a path of UTF-8").to_owned()
    }

    fn file(&self, name: &str, text: &str) -> String {
        let path = self.path(name);
        std::fs::write(&path, text).expect("the file is written");
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The pack of a guard: an event whose answers are joined by their names, one whose
/// first answer counts, one that takes none, and two actions.
const GUARD: &str = r#"{
  "pack": "guard",
  "version": 3,
  "actions": [
    {"name": "note.add", "main": "text", "effect": ["writes"],
     "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}},
    {"name": "note.count", "gives": {"type": "integer"}}
  ],
  "events": [
    {"name": "tool.use", "within": 3,
     "fields": {"type": "object"},
     "answers": [
       {"name": "deny", "main": "text",
        "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}},
       {"name": "allow"}
     ],
     "combine": ["deny", "allow"]},
    {"name": "http.get", "asked_for": {"type": "string"}, "fields": {"type": "object"},
     "answers": [
       {"name": "respond", "main": "status",
        "params": {"type": "object",
                   "properties": {"status": {"type": "integer"}, "text": {"type": "string"}},
                   "required": ["status"]}}
     ],
     "combine": "first"},
    {"name": "tick", "fields": {"type": "object"}}
  ]
}"#;

/// The pack of a listener for hooks, as the transcripts of the RFC have it: with the
/// seconds that it waits for the answer to a request that is posted.
fn hooks(within: &str) -> String {
    let respond = r#"{"name": "respond", "main": "status",
        "params": {"type": "object",
                   "properties": {"status": {"type": "integer"}, "text": {"type": "string"}},
                   "required": ["status"]}}"#;
    format!(
        r#"{{
  "pack": "hooks",
  "version": 1,
  "actions": [
    {{"name": "http.send", "main": "text",
     "params": {{"type": "object", "properties": {{"text": {{"type": "string"}}}}, "required": ["text"]}}}}
  ],
  "events": [
    {{"name": "http.get", "asked_for": {{"type": "string"}}, "fields": {{"type": "object"}},
     "answers": [{respond}], "combine": "first"}},
    {{"name": "http.post", "asked_for": {{"type": "string"}}, "fields": {{"type": "object"}},
     "within": {within},
     "answers": [{respond}], "combine": "first"}}
  ]
}}"#
    )
}

/// What a source of `sh` begins with. It says a line on its output, or two lines in
/// one write, which the host then reads together; it hears a line of the host and
/// writes it into the file of its first word; and for the rest it ends its output,
/// and hears until its input ends.
const SOURCE: &str = r#"heard="$1"
say() { printf '%s\n' "$1"; }
say2() {
  cat <<EOF
$1
$2
EOF
}
hear() { IFS= read -r line || exit 3; printf '%s\n' "$line" >> "$heard"; }
rest() { exec 1>&-; while IFS= read -r line; do printf '%s\n' "$line" >> "$heard"; done; }
"#;

const HELLO: &str =
    "say '{\"kind\": \"hello\", \"protocol\": 0, \"pack\": \"guard\", \"version\": 3}'\n";

/// A source that tidies up at TERM does this first.
const TIDIES: &str = "trap 'printf \"tidied up\\n\" >> \"$heard\"; exit 0' TERM\n";
/// And this last, while it has nothing to do. It does not `wait` for a long `sleep`: macOS
/// loses a signal that comes while a process becomes another program, as that `sleep` does,
/// and the `sh` of macOS then waits for it to the end before it does what it does at TERM.
/// A shell may say of the short one that TERM ended it: nobody is to hear that.
const TURNS: &str = "exec 2> /dev/null\nwhile :; do sleep 0.05; done\n";

fn cotl() -> Command {
    common::command(env!("CARGO_BIN_EXE_cotl"))
}

/// The words of the host on a file of rules and a pack, with a shell as its source
/// that does the steps: the options stand first.
fn words(scratch: &Scratch, options: &[&str], rules: &str, pack: &str, steps: &str) -> Vec<String> {
    let rules = scratch.file("rules.cotl", rules);
    let pack = scratch.file("pack.json", pack);
    let source = format!("{SOURCE}{steps}");
    let heard = scratch.path("heard");
    let mut words: Vec<String> = options.iter().map(|option| (*option).to_owned()).collect();
    for word in [
        &rules, "--pack", &pack, "--", "sh", "-c", &source, "sh", &heard,
    ] {
        words.push(word.to_owned());
    }
    words
}

/// The lines that the source heard.
fn heard(scratch: &Scratch) -> Vec<String> {
    let heard = std::fs::read_to_string(scratch.path("heard")).unwrap_or_default();
    heard.lines().map(str::to_owned).collect()
}

/// Sends TERM to a program.
fn term(id: u32) {
    let sent = Command::new("kill")
        .args(["-TERM", &id.to_string()])
        .status()
        .expect("kill starts");
    assert!(sent.success());
}

/// Waits for the host to end. A source of these tests waits for the host, and a
/// rule for the source: where the host does not say what such a source waits for,
/// neither ends. The host is then ended, and the test fails with what was heard.
fn awaited(scratch: &Scratch, tool: Running) -> Output {
    tool.ended_within_or(WITHIN, || {
        format!("; the source heard {:#?}", heard(scratch))
    })
}

/// The host with such a source, to its end: how it ended, and what the source heard.
fn spoken(
    scratch: &Scratch,
    options: &[&str],
    rules: &str,
    pack: &str,
    steps: &str,
) -> (Output, Vec<String>) {
    let tool = cotl()
        .arg("serve")
        .args(words(scratch, options, rules, pack, steps))
        .env("HOOK_TOKEN", "t")
        .env("TZ", "UTC")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .started();
    let ended = awaited(scratch, tool);
    (ended, heard(scratch))
}

/// As [`spoken`], with TERM sent to the host once the source has heard so many
/// lines: and how long the host took to end from then.
fn signalled(
    scratch: &Scratch,
    rules: &str,
    pack: &str,
    steps: &str,
    lines: usize,
) -> (Output, Vec<String>, Duration) {
    let tool = cotl()
        .arg("serve")
        .args(words(scratch, &[], rules, pack, steps))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .started();
    let began = Instant::now();
    while heard(scratch).len() < lines {
        assert!(
            began.elapsed() < Duration::from_secs(60),
            "the source heard {:#?}",
            heard(scratch)
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    // The time is taken before the signal is sent: the host counts from when the
    // signal came, which is no earlier, so that what the host waits is never
    // more than what is measured here.
    let sent = Instant::now();
    term(tool.id());
    let ended = awaited(scratch, tool);
    (ended, heard(scratch), sent.elapsed())
}

fn out(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn err(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// The blocks of the RFC that are fenced as text.
fn blocks() -> Vec<String> {
    let mut blocks = Vec::new();
    let mut open: Option<String> = None;
    for line in RFC_0019.lines() {
        match &mut open {
            None if line == "```text" => open = Some(String::new()),
            None => {}
            Some(_) if line == "```" => blocks.extend(open.take()),
            Some(text) => {
                text.push_str(line);
                text.push('\n');
            }
        }
    }
    blocks
}

/// The transcript of the RFC that holds a text: its lines of JSON, each with whether
/// the source says it. What stands between them in words is for a reader.
fn transcript(holds: &str) -> Vec<(bool, String)> {
    let all = blocks();
    let mut found = all.iter().filter(|block| {
        block.contains(holds) && (block.contains("source  {") || block.contains("host    {"))
    });
    let (Some(block), None) = (found.next(), found.next()) else {
        panic!("one transcript of the RFC holds `{holds}`");
    };
    let mut lines = Vec::new();
    for line in block.lines() {
        if let Some(said) = line.strip_prefix("source  {") {
            lines.push((true, format!("{{{said}")));
        } else if let Some(said) = line.strip_prefix("host    {") {
            lines.push((false, format!("{{{said}")));
        }
    }
    lines
}

/// The steps of a source that plays a transcript: it says its own lines, and hears
/// one line of the host for each that the transcript gives the host.
fn played(lines: &[(bool, String)]) -> String {
    let mut steps = String::new();
    for (of_source, line) in lines {
        if *of_source {
            assert!(!line.contains('\''), "{line}");
            steps.push_str(&format!("say '{line}'\n"));
        } else {
            steps.push_str("hear\n");
        }
    }
    steps
}

/// The lines of a transcript that the host says.
fn of_host(lines: &[(bool, String)]) -> Vec<String> {
    let of_host = lines.iter().filter(|(of_source, _)| !of_source);
    of_host.map(|(_, line)| line.clone()).collect()
}

/// What the source leaves without a word when its output ends fails in the order in which
/// it was asked for.
#[test]
fn the_calls_that_a_source_leaves_fail_in_their_order() {
    let scratch = Scratch::new("no-word");
    let rules = r#"on tick mode parallel 20 {
  note.count else {
    out.print f"{event.n}"
    stop
  }
}
"#;
    let mut steps = format!("{HELLO}hear\n");
    for n in 1..=12 {
        steps += &format!(
            "say '{{\"kind\": \"event\", \"name\": \"tick\", \"fields\": {{\"n\": {n}}}}}'\nhear\n"
        );
    }
    let (ended, _) = spoken(&scratch, &[], rules, GUARD, &steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    let numbers: Vec<String> = (1..=12).map(|n| n.to_string()).collect();
    assert_eq!(out(&ended).lines().collect::<Vec<_>>(), numbers);
}

#[test]
fn the_transcript_of_a_source_that_takes_answers_is_played() {
    let scratch = Scratch::new("hooks");
    // The rules are those that the RFC shows above the transcript.
    let all = blocks();
    let rules = all
        .iter()
        .find(|block| block.contains("fn signed(request)"))
        .expect("the rules of the listener");
    let lines = transcript("\"kind\": \"hello\", \"protocol\": 0, \"pack\": \"hooks\"");
    assert_eq!(lines.len(), 6);
    let steps = format!("{}rest\n", played(&lines));
    let (ended, heard) = spoken(&scratch, &[], rules, &hooks("60"), &steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(heard, of_host(&lines));
    assert_eq!(out(&ended), "");
    // The second request carries no token: reading its header fails, a condition
    // that fails does not hold, and the host says so.
    let told = err(&ended);
    let told: Vec<&str> = told.lines().collect();
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(
        told[0]
            .ends_with("rules.cotl:8: failed: not_there: the record has no field `x-hook-token`"),
        "{told:?}"
    );
}

#[test]
fn the_transcript_of_an_event_that_two_rules_answer_is_played() {
    let scratch = Scratch::new("two");
    let rules = r#"# Two rules of one event: each is set off, and the pack says whose answer counts.

on tool.use when event.tool == "shell" => allow()

# A push from another branch than the main one is refused.
#
# The rule stands on the line that the transcript names.

on tool.use when event.command == "git push" => deny("not on main")
"#;
    let lines = transcript("\"event\": \"a1\"");
    assert_eq!(lines.len(), 2);
    let steps = format!("{HELLO}hear\n{}rest\n", played(&lines));
    let (ended, heard) = spoken(&scratch, &["--trace"], rules, GUARD, &steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(
        heard[0],
        r#"{"kind": "watches", "watches": [{"watch": 1, "name": "tool.use"}]}"#
    );
    assert_eq!(heard[1..], of_host(&lines));
    // Both rules were set off, as the transcript says in words.
    let told = err(&ended);
    let told: Vec<&str> = told
        .lines()
        .map(|line| {
            line.rsplit_once("rules.cotl:")
                .map_or(line, |(_, rest)| rest)
        })
        .collect();
    assert_eq!(told, ["3: on tool.use", "9: on tool.use"]);
}

#[test]
fn the_transcript_of_an_event_past_its_time_is_played() {
    let scratch = Scratch::new("late");
    // The rule of the transcript waits for a program. This one waits for the
    // source, twice, so that the place of the answer among the calls says when it
    // was written: the source lets the rule go on from its second call only when
    // it has heard the answer.
    let rules = r#"on http.get "/health" => respond(200, text="ok")

on http.post "/hooks/deploy" {
  http.send "building"
  http.send "still building"
  out.print "in place"
  return respond(200, text="in place")
}
"#;
    let lines = transcript("ten seconds pass");
    assert_eq!(lines.len(), 2);
    let steps = format!(
        r#"say '{{"kind": "hello", "protocol": 0, "pack": "hooks", "version": 1}}'
hear
say '{}'
hear
say '{{"kind": "done", "call": 1}}'
hear
hear
say '{{"kind": "done", "call": 2}}'
rest
"#,
        lines[0].1
    );
    // The pack of the transcript waits ten seconds. This one waits a third of one,
    // so that the test does not take ten: the lines are the same.
    let (ended, heard) = spoken(&scratch, &[], rules, &hooks("0.3"), &steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(
        heard[1..3],
        [
            r#"{"kind": "call", "call": 1, "do": "http.send", "with": {"text": "building"}, "event": 9}"#,
            r#"{"kind": "call", "call": 2, "do": "http.send", "with": {"text": "still building"}, "event": 9}"#,
        ]
    );
    // The answer is nothing. It came while the run waited, and not when the event
    // was looked at; and it is the one answer: what the rule gave after the
    // event's time is dropped.
    assert_eq!(heard[3..], of_host(&lines));
    // The run went on after the answer was written, to its end.
    assert_eq!(out(&ended), "in place\n");
    assert_eq!(err(&ended), "");
}
#[test]
fn the_transcript_of_a_call_of_an_action_of_the_source_is_played() {
    let scratch = Scratch::new("call");
    let rules = r#"on http.get "/health" => respond(200, text="ok")

on http.post "/hooks/deploy" {
  http.send "building"
  http.send "done" else {
    out.print f"{failed.code}: {failed.message} ({failed.final})"
  }
}
"#;
    // The event of the transcript before this one sets the run off.
    let event = &transcript("ten seconds pass")[0];
    let lines = transcript("\"do\": \"http.send\"");
    assert_eq!(lines.len(), 4);
    let steps = format!(
        "say '{{\"kind\": \"hello\", \"protocol\": 0, \"pack\": \"hooks\", \"version\": 1}}'\nhear\nsay '{}'\n{}rest\n",
        event.1,
        played(&lines)
    );
    let (ended, heard) = spoken(&scratch, &[], rules, &hooks("60"), &steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(heard[1..3], of_host(&lines));
    // The run gave nothing, so nothing is answered to its event: that is said when
    // the run has ended, and the source hears it though its output has ended.
    assert_eq!(heard[3..], [r#"{"kind": "answer", "event": 9}"#]);
    assert_eq!(out(&ended), "not_there: the client has gone (true)\n");
    assert_eq!(err(&ended), "");
}

#[test]
fn a_source_whose_hello_is_not_that_of_the_pack_is_ended_and_nothing_is_done() {
    let scratch = Scratch::new("hello");
    let rules = "on tick {\n  out.print \"set off\"\n}\n";
    let tick = "say '{\"kind\": \"event\", \"name\": \"tick\"}'\n";
    for (hello, why) in [
        (
            r#"say '{"kind": "hello", "protocol": 1, "pack": "guard", "version": 3}'"#,
            "it speaks the protocol 1, and this host speaks 0",
        ),
        (
            r#"say '{"kind": "hello", "pack": "guard", "version": 3}'"#,
            "it speaks the protocol none, and this host speaks 0",
        ),
        (
            r#"say '{"kind": "hello", "protocol": 0, "pack": "guards", "version": 3}'"#,
            "it gives the pack \"guards\", and the file of the pack is of `guard`",
        ),
        (
            r#"say '{"kind": "hello", "protocol": 0, "pack": "guard", "version": 2}'"#,
            "it gives version 2 of the pack `guard`, and the file of the pack is of version 3",
        ),
        (
            r#"say '{"kind": "event", "name": "tick"}'"#,
            "its first line is no `hello`",
        ),
        (
            "say 'hello'",
            "its first line is no `hello`: the line is no object of JSON",
        ),
        ("exit 0", "its output ended before its `hello`"),
    ] {
        let steps = format!("{hello}\n{tick}rest\n");
        let (ended, heard) = spoken(&scratch, &[], rules, GUARD, &steps);
        assert_eq!(ended.status.code(), Some(2), "{hello}");
        assert!(
            err(&ended).starts_with(&format!("cotl serve: the source: {why}")),
            "{hello}: {}",
            err(&ended)
        );
        assert_eq!(err(&ended).lines().count(), 1, "{}", err(&ended));
        // No rule was set off, and the source was told nothing.
        assert_eq!(out(&ended), "");
        assert!(heard.is_empty(), "{heard:?}");
    }

    // A source that says nothing has five seconds, and is ended then.
    let rules = scratch.file("rules.cotl", rules);
    let pack = scratch.file("pack.json", GUARD);
    let long = own_time(19);
    let began = Instant::now();
    let ended = cotl()
        .args(["serve", &rules, "--pack", &pack, "--", "sleep", &long])
        .ended();
    let took = began.elapsed();
    assert_eq!(ended.status.code(), Some(2));
    assert_eq!(
        err(&ended),
        "cotl serve: the source: no `hello` came within 5 s\n"
    );
    assert!(
        took >= Duration::from_secs(5) && took < Duration::from_secs(9),
        "{took:?}"
    );
    assert_eq!(running_as(&format!("sleep {long}")), "");
}

#[test]
fn the_command_line_takes_one_way_to_take_the_source() {
    let scratch = Scratch::new("words");
    let rules = scratch.file("rules.cotl", "on tick {\n  out.print \"set off\"\n}\n");
    let pack = scratch.file("pack.json", GUARD);
    let no_pack = scratch.path("none.json");
    let wrong = scratch.file("wrong.json", "{\"pack\": 3}");
    // A pack whose action has the name of one of the host's own.
    let meets = scratch.file(
        "meets.json",
        r#"{"pack": "mine", "version": 1, "actions": [{"name": "proc.run"}], "events": [{"name": "tick"}]}"#,
    );
    // What the system says of a file that is not there, as the tool hands it on.
    let no_file = std::fs::read(&no_pack).expect_err("no file of that name is there");
    let none = format!("cotl serve: {no_pack}: {no_file}\n");
    let no_text =
        format!("cotl serve: {wrong}: pack: a string was expected, and this is a number\n");
    for (words, why) in [
        (
            vec![&rules, "--pack", &pack, "--lines", "tick", "--", "true"],
            "cotl serve: --lines and --pack are two ways to take the one source",
        ),
        (
            vec![&rules, "--pack", &pack],
            "cotl serve: --pack gives the pack of a program, which stands after `--`",
        ),
        (
            vec![&rules, "--pack"],
            "cotl serve: --pack takes the file of the pack of the source\nusage: cotl serve ",
        ),
        (
            vec![&rules, "--pack", &pack, "--pack", &pack, "--", "true"],
            "cotl serve: --pack is given twice\nusage: cotl serve ",
        ),
        (
            vec![&rules, "--", "true"],
            "cotl serve: the program after `--` is a source: --lines NAME says what its lines are, or --pack FILE gives its pack",
        ),
        (
            vec![&rules, "--pack", &no_pack, "--", "true"],
            none.as_str(),
        ),
        (
            vec![&rules, "--pack", &wrong, "--", "true"],
            no_text.as_str(),
        ),
        (
            vec![&rules, "--pack", &meets, "--", "true"],
            "cotl serve: the source: the packs `proc` and `mine` both have `proc.run`, and the place `serve` mounts both\n",
        ),
    ] {
        let ended = cotl().arg("serve").args(&words).ended();
        assert_eq!(ended.status.code(), Some(2), "{words:?}");
        assert!(err(&ended).starts_with(why), "{words:?}: {}", err(&ended));
        assert_eq!(out(&ended), "");
    }
}

#[test]
fn a_line_that_the_host_does_not_take_is_passed_over_and_told() {
    let scratch = Scratch::new("passed");
    let rules = r#"on tick {
  out.print f"tick {event.n ?? 0}"
}

on tool.use => allow()
"#;
    let steps = format!(
        r#"{HELLO}hear
say '{{"kind": "ping"}}'
say 'not json'
say '{{"kind": "hello", "protocol": 0, "pack": "guard", "version": 3}}'
say '{{"kind": "event", "event": 1, "name": "door.open"}}'
hear
say '{{"kind": "event", "event": 2, "name": "tool.use", "fields": 3}}'
hear
say '{{"kind": "event", "name": "tool.use"}}'
say '{{"kind": "event", "name": "tick", "watches": [1, 2, 7], "fields": {{"n": 1}}}}'
say '{{"kind": "done", "call": 4}}'
say '{{"kind": "event", "event": 3, "name": "tool.use", "more": true, "fields": {{}}}}'
hear
say '{{"kind": "event", "name": "tick", "fields": {{"n": 2}}}}'
rest
"#
    );
    let (ended, heard) = spoken(&scratch, &[], rules, GUARD, &steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    // The events that the host took set their rules off: a watch that is not of
    // the event is passed over, and the others of the line count.
    assert_eq!(out(&ended), "tick 1\ntick 2\n");
    // An event that is refused is answered with nothing, where the host could read
    // what the source calls it; and a field that the host does not know is ignored.
    // Of two things of one kind, as the two watches here, the host tells the first
    // in a minute.
    assert_eq!(
        heard[1..],
        [
            r#"{"kind": "answer", "event": 1, "refused": true}"#,
            r#"{"kind": "answer", "event": 2, "refused": true}"#,
            r#"{"kind": "answer", "event": 3, "answer": "allow", "with": {}}"#,
        ]
    );
    let told = err(&ended);
    let told: Vec<&str> = told.lines().collect();
    assert_eq!(
        told,
        [
            "cotl serve: a line of the source is passed over: a line of the kind `ping` is none that the host takes",
            "cotl serve: a line of the source is passed over: the line is no object of JSON: the text is no JSON: this begins no value of JSON (at byte 0)",
            "cotl serve: a line of the source is passed over: a `hello` is its first line alone",
            "cotl serve: an event of the source is refused: `door.open` is no event of its pack",
            "cotl serve: a line of the source is passed over: the `fields` of the event `tool.use` are no object",
            "cotl serve: an event `tool.use` of the source takes an answer, and has no `event` by which it could be answered",
            "cotl serve: an event `tick` of the source names the watch 2, which is no watch of that event",
            "cotl serve: a line of the source is passed over: it says what became of a call that the host did not make",
        ]
    );
}

/// Each of three events that come at once has a run of its own, also where the rule waits for
/// the source before it answers. A rule that says `mode single` answers the first alone.
#[test]
fn a_rule_that_answers_answers_each_event() {
    let scratch = Scratch::new("prints");
    let events = r#"printf '%s\n' '{"kind": "event", "event": "a", "name": "tool.use", "fields": {"n": "1"}}' '{"kind": "event", "event": "b", "name": "tool.use", "fields": {"n": "2"}}' '{"kind": "event", "event": "c", "name": "tool.use", "fields": {"n": "3"}}'"#;
    let checked = |rules: &str| {
        let rules = scratch.file("checked.cotl", rules);
        let pack = scratch.file("checked.json", GUARD);
        let ended = cotl()
            .args(["check", &rules, "--place", "serve", "--pack", &pack])
            .ended();
        assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
        out(&ended) + &err(&ended)
    };
    let prints =
        "on tool.use {\n  out.print event.n\n  out.error event.n\n  return deny(event.n)\n}\n";
    assert_eq!(checked(prints), "ok: 1 file\n");
    let steps = format!("{HELLO}hear\n{events}\nhear\nhear\nhear\nrest\n");
    let (ended, heard) = spoken(&scratch, &[], prints, GUARD, &steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(
        (out(&ended), err(&ended)),
        ("1\n2\n3\n".into(), "1\n2\n3\n".into())
    );
    let denied = |event: &str, n: u8| {
        format!(
            r#"{{"kind": "answer", "event": "{event}", "answer": "deny", "with": {{"text": "{n}"}}}}"#
        )
    };
    assert_eq!(heard[1..], [denied("a", 1), denied("b", 2), denied("c", 3)]);

    let waits = "on tool.use {\n  note.add event.n\n  return deny(event.n)\n}\n";
    assert_eq!(checked(waits), "ok: 1 file\n");
    let say = |call: u8| format!(r#"say '{{"kind": "done", "call": {call}}}'"#);
    let done = [say(1), say(2), say(3)].join("\n");
    let hears = "hear\nhear\nhear";
    let steps = format!("{HELLO}hear\n{events}\n{hears}\n{done}\n{hears}\nrest\n");
    let beside = Scratch::new("prints-beside");
    let (ended, heard) = spoken(&beside, &[], waits, GUARD, &steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert!(
        heard[1..4]
            .iter()
            .all(|line| line.contains(r#""kind": "call""#))
    );
    assert_eq!(heard[4..], [denied("a", 1), denied("b", 2), denied("c", 3)]);

    let waits = waits.replace("on tool.use {", "on tool.use mode single {");
    let done = r#"say '{"kind": "done", "call": 1}'"#;
    let steps = format!("{HELLO}hear\n{events}\nhear\nhear\nhear\n{done}\nhear\nrest\n");
    let second = Scratch::new("prints-not");
    let (ended, heard) = spoken(&second, &[], &waits, GUARD, &steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(
        heard[2..],
        [
            r#"{"kind": "answer", "event": "b", "busy": 1}"#.to_owned(),
            r#"{"kind": "answer", "event": "c", "busy": 1}"#.to_owned(),
            denied("a", 1),
        ]
    );
}

#[test]
fn a_rule_that_is_not_set_off_by_its_mode_has_answered_nothing() {
    let scratch = Scratch::new("mode");
    // Each run waits for the source, so that the source says when it ends.
    let rules = r#"on tool.use mode single when event.mode == "single" {
  note.add "single"
  return allow()
}

on tool.use mode queue 3 when event.mode == "queue" {
  note.add "queue"
  return deny(event.n)
}

on tool.use mode restart when event.mode == "restart" {
  defer { note.add "ending" }
  note.add "restart"
  return deny(event.n)
}
"#;
    let steps = format!(
        r#"{HELLO}hear
say '{{"kind": "event", "event": "s1", "name": "tool.use", "fields": {{"mode": "single"}}}}'
hear
say '{{"kind": "event", "event": "s2", "name": "tool.use", "fields": {{"mode": "single"}}}}'
hear
say '{{"kind": "done", "call": 1}}'
hear
say '{{"kind": "event", "event": "q1", "name": "tool.use", "fields": {{"mode": "queue", "n": "one"}}}}'
hear
say '{{"kind": "event", "event": "q2", "name": "tool.use", "fields": {{"mode": "queue", "n": "two"}}}}'
say '{{"kind": "done", "call": 2}}'
hear
hear
say '{{"kind": "done", "call": 3}}'
hear
say '{{"kind": "event", "event": "r1", "name": "tool.use", "fields": {{"mode": "restart", "n": "one"}}}}'
hear
say '{{"kind": "event", "event": "r2", "name": "tool.use", "fields": {{"mode": "restart", "n": "two"}}}}'
hear
say '{{"kind": "event", "event": "r3", "name": "tool.use", "fields": {{"mode": "restart", "n": "three"}}}}'
hear
say '{{"kind": "done", "call": 5}}'
hear
hear
say '{{"kind": "done", "call": 6}}'
hear
say '{{"kind": "done", "call": 7}}'
rest
"#
    );
    let (ended, heard) = spoken(&scratch, &[], rules, GUARD, &steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(
        heard[1..],
        [
            // With `single`, the second event sets nothing off while the run of
            // the first goes on: nothing is answered to it, at once.
            r#"{"kind": "call", "call": 1, "do": "note.add", "with": {"text": "single"}, "event": "s1"}"#,
            r#"{"kind": "answer", "event": "s2", "busy": 1}"#,
            r#"{"kind": "answer", "event": "s1", "answer": "allow", "with": {}}"#,
            // With `queue`, the second waits its turn, and is answered after it.
            r#"{"kind": "call", "call": 2, "do": "note.add", "with": {"text": "queue"}, "event": "q1"}"#,
            r#"{"kind": "answer", "event": "q1", "answer": "deny", "with": {"text": "one"}}"#,
            r#"{"kind": "call", "call": 3, "do": "note.add", "with": {"text": "queue"}, "event": "q2"}"#,
            r#"{"kind": "answer", "event": "q2", "answer": "deny", "with": {"text": "two"}}"#,
            // With `restart`, the run of the first event is ended when the second
            // comes, and stays in its deferred step until the source lets it go. Of
            // the events that come until then, the last has the next run: the one
            // between has answered nothing when the last comes, and the first when
            // its run has ended.
            r#"{"kind": "call", "call": 4, "do": "note.add", "with": {"text": "restart"}, "event": "r1"}"#,
            r#"{"kind": "call", "call": 5, "do": "note.add", "with": {"text": "ending"}, "event": "r1"}"#,
            r#"{"kind": "answer", "event": "r2", "busy": 1}"#,
            r#"{"kind": "answer", "event": "r1", "busy": 1}"#,
            r#"{"kind": "call", "call": 6, "do": "note.add", "with": {"text": "restart"}, "event": "r3"}"#,
            // What a run gave is its answer once its deferred steps are done.
            r#"{"kind": "call", "call": 7, "do": "note.add", "with": {"text": "ending"}, "event": "r3"}"#,
            r#"{"kind": "answer", "event": "r3", "answer": "deny", "with": {"text": "three"}}"#,
        ]
    );
    assert_eq!(err(&ended), "");
}
/// Whoever asked has gone: the program that a rule started for the answer is ended, and the
/// rule that works for itself goes on.
#[test]
fn a_cancel_ends_what_is_done_for_the_answer_alone() {
    let scratch = Scratch::new("cancel");
    let (began, ended) = (scratch.path("began"), scratch.path("ended"));
    let rules = format!(
        r#"on tool.use mode single when event.n == 1 {{
  defer {{ note.add "stopped" }}
  proc.read ["sh", "-c", "trap 'echo ended > {ended}; exit 0' TERM; echo began > {began}; while :; do sleep 0.05; done"] errors="drop"
  note.add "never"
  return deny("too late")
}}

on tool.use mode single when event.n == 1 {{
  note.add "works"
  note.add "on"
}}
"#
    );
    let steps = format!(
        r#"{HELLO}hear
say '{{"kind": "event", "event": "e1", "name": "tool.use", "fields": {{"n": 1}}}}'
hear
until [ -s {began} ]; do sleep 0.02; done
say '{{"kind": "cancel", "event": "e1"}}'
hear
hear
say '{{"kind": "done", "call": 2}}'
say '{{"kind": "done", "call": 1}}'
hear
say2 '{{"kind": "cancel", "event": "e1"}}' '{{"kind": "cancel", "event": 7}}'
say '{{"kind": "cancel", "event": null}}'
say '{{"kind": "event", "event": "e2", "name": "tool.use", "fields": {{"n": 2}}}}'
hear
say '{{"kind": "done", "call": 3}}'
rest
"#
    );
    let (host, heard) = spoken(&scratch, &[], &rules, GUARD, &steps);
    assert_eq!(host.status.code(), Some(0), "{}", err(&host));
    assert_eq!(
        heard[1..],
        [
            r#"{"kind": "call", "call": 1, "do": "note.add", "with": {"text": "works"}, "event": "e1"}"#,
            r#"{"kind": "answer", "event": "e1"}"#,
            r#"{"kind": "call", "call": 2, "do": "note.add", "with": {"text": "stopped"}, "event": "e1"}"#,
            r#"{"kind": "call", "call": 3, "do": "note.add", "with": {"text": "on"}, "event": "e1"}"#,
            r#"{"kind": "answer", "event": "e2"}"#,
        ]
    );
    assert_eq!(
        std::fs::read_to_string(&ended).expect("the file"),
        "ended\n"
    );
    // A cancel and an answer may cross, so one for an event that waits for no answer is told
    // to nobody. One that names no event is a mistake of the source.
    assert_eq!(
        err(&host),
        "cotl serve: a line of the source is passed over: the `event` of a `cancel` is a text or a whole number\n"
    );
}

/// A rule that denies, and whose answer is more than a line may be: it is not taken for one
/// that has nothing against the event.
#[test]
fn an_answer_that_no_line_holds_is_a_rule_that_failed() {
    let scratch = Scratch::new("large-answer");
    let place = scratch.file(
        "place.json",
        r#"{"place": "short", "level": 2, "packs": ["clock", "env", "file", "files", "proc", "out", "script"],
            "only": ["out.*"], "units": 10000000, "calls": 10000, "parallel": 64,
            "limits": {"text": 20000, "list": 1000}}"#,
    );
    // Each quote takes two bytes in the line of the answer.
    let rules = "on tool.use => deny(replace(event.pad, \"a\", \"\\\"\"))\n";
    let steps = format!(
        r#"{HELLO}hear
pad=$(printf '%012000d' 0 | tr 0 a)
say "{{\"kind\": \"event\", \"event\": 1, \"name\": \"tool.use\", \"fields\": {{\"pad\": \"$pad\"}}}}"
hear
rest
"#
    );
    let (ended, heard) = spoken(&scratch, &["--place", &place], rules, GUARD, &steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(
        heard[1..],
        [r#"{"kind": "answer", "event": 1, "failed": 1}"#]
    );
    assert!(
        err(&ended).starts_with(
            "cotl serve: an answer cannot be written, and nothing is answered: limit: "
        ),
        "{}",
        err(&ended)
    );
}

#[test]
fn an_answer_is_said_when_it_is_known_and_not_before() {
    let scratch = Scratch::new("known");
    // A rule that takes long calls the source twice: the source lets it go on, and
    // so the place of an answer between the two calls says when it was known.
    let rules = r#"on http.get "/slow" {
  note.add "the first rule goes on"
  note.add "the first rule ends"
  if event.first {
    return respond(200, text="first")
  }
}

on http.get "/slow" => respond(200, text="second")

on http.get "/quick" => respond(200, text="quick")

on http.get "/quick" {
  note.add "the second rule goes on"
  note.add "the second rule ends"
  return respond(500)
}

on tool.use when event.late == "allow" {
  note.add "the rule that allows goes on"
  note.add "the rule that allows ends"
  return allow()
}

on tool.use when event.late == "allow" => deny("at once")

on tool.use when event.late == "deny" {
  note.add "the rule that denies goes on"
  note.add "the rule that denies ends"
  return deny("late")
}

on tool.use when event.late == "deny" => allow()

on tool.use when event.late == "both" {
  note.add "the rule that denies first goes on"
  note.add "the rule that denies first ends"
  return deny("slow")
}

on tool.use when event.late == "both" => deny("fast")
"#;
    // After each event the source hears three lines, and says what became of the
    // first call when it has heard the first, and of the second after the second.
    // An answer that is known at once is the second line, before the rule that
    // takes long went on. One that waits for that rule is the third.
    let mut steps = format!("{HELLO}hear\n");
    let events = [
        r#"{"kind": "event", "event": 1, "name": "http.get", "watches": [1], "fields": {"first": true}}"#,
        r#"{"kind": "event", "event": 2, "name": "http.get", "watches": [1], "fields": {"first": false}}"#,
        r#"{"kind": "event", "event": 3, "name": "http.get", "watches": [2]}"#,
        r#"{"kind": "event", "event": 4, "name": "tool.use", "fields": {"late": "allow"}}"#,
        r#"{"kind": "event", "event": 5, "name": "tool.use", "fields": {"late": "deny"}}"#,
        r#"{"kind": "event", "event": 6, "name": "tool.use", "fields": {"late": "both"}}"#,
    ];
    for (at, event) in events.iter().enumerate() {
        let (first, second) = (2 * at + 1, 2 * at + 2);
        // Whether the answer is known before the rule that takes long goes on.
        let at_once = [2, 3, 5].contains(&at);
        steps.push_str(&format!("say '{event}'\nhear\n"));
        if at_once {
            steps.push_str("hear\n");
        }
        steps.push_str(&format!(
            "say '{{\"kind\": \"done\", \"call\": {first}}}'\nhear\nsay '{{\"kind\": \"done\", \"call\": {second}}}'\n"
        ));
        if !at_once {
            steps.push_str("hear\n");
        }
        // The rule that takes long has ended before the next event comes: its
        // last call was answered in a line before that of the event.
    }
    steps.push_str("rest\n");
    let (ended, mut heard) = spoken(&scratch, &[], rules, GUARD, &steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    // An answer that is known at once and the first call of the rule that takes
    // long are written in the same turn of the host. Which of the two comes first
    // is the host's own: the call stands first here.
    for at in [7, 10, 16] {
        if heard
            .get(at)
            .is_some_and(|line| line.contains("\"answer\""))
        {
            heard.swap(at, at + 1);
        }
    }
    let call = |call: usize, text: &str, event: usize| {
        format!(
            r#"{{"kind": "call", "call": {call}, "do": "note.add", "with": {{"text": "{text}"}}, "event": {event}}}"#
        )
    };
    assert_eq!(
        heard,
        [
            r#"{"kind": "watches", "watches": [{"watch": 1, "name": "http.get", "asked": "/slow"}, {"watch": 2, "name": "http.get", "asked": "/quick"}, {"watch": 3, "name": "tool.use"}]}"#.to_owned(),
            // With "first", the answer of the second rule waits for the first rule,
            // which stands before it: for what it answers,
            call(1, "the first rule goes on", 1),
            call(2, "the first rule ends", 1),
            r#"{"kind": "answer", "event": 1, "answer": "respond", "with": {"status": 200, "text": "first"}}"#.to_owned(),
            // and for its end where it answers nothing.
            call(3, "the first rule goes on", 2),
            call(4, "the first rule ends", 2),
            r#"{"kind": "answer", "event": 2, "answer": "respond", "with": {"status": 200, "text": "second"}}"#.to_owned(),
            // The answer of the first rule is known at once, and the second rule
            // goes on after it.
            call(5, "the second rule goes on", 3),
            r#"{"kind": "answer", "event": 3, "answer": "respond", "with": {"status": 200, "text": "quick"}}"#.to_owned(),
            call(6, "the second rule ends", 3),
            // With a list, the answer that stands first in it is known at once.
            call(7, "the rule that allows goes on", 4),
            r#"{"kind": "answer", "event": 4, "answer": "deny", "with": {"text": "at once"}}"#.to_owned(),
            call(8, "the rule that allows ends", 4),
            // Another answer waits for the rules that still run.
            call(9, "the rule that denies goes on", 5),
            call(10, "the rule that denies ends", 5),
            r#"{"kind": "answer", "event": 5, "answer": "deny", "with": {"text": "late"}}"#.to_owned(),
            // Of two rules that give the answer which stands first in the list, the
            // one that has given it when it is written counts: the rule before it
            // that takes long holds nothing back.
            call(11, "the rule that denies first goes on", 6),
            r#"{"kind": "answer", "event": 6, "answer": "deny", "with": {"text": "fast"}}"#.to_owned(),
            call(12, "the rule that denies first ends", 6),
        ]
    );
    assert_eq!(out(&ended), "");
    assert_eq!(err(&ended), "");
}

/// A source had its own `ask.confirm` before this host had a pack `ask`. The source does it
/// still, whatever its pack is called.
#[test]
fn a_source_does_its_action_that_has_the_name_of_a_later_one_of_the_host() {
    for name in ["guard", "ask"] {
        let scratch = Scratch::new(&format!("later-{name}"));
        let rules = "on tick {\n  ask.confirm \"Go?\" as said\n  out.print said\n}\n";
        let pack = GUARD
            .replace("\"pack\": \"guard\"", &format!("\"pack\": \"{name}\""))
            .replace("note.add", "ask.confirm");
        let hello = HELLO.replace("guard", name);
        let steps = format!(
            r#"{hello}hear
say '{{"kind": "event", "name": "tick", "fields": {{}}}}'
hear
say '{{"kind": "done", "call": 1, "gives": "theirs"}}'
rest
"#
        );
        let (ended, heard) = spoken(&scratch, &[], rules, &pack, &steps);
        assert_eq!(
            (ended.status.code(), out(&ended).as_str()),
            (Some(0), "theirs\n"),
            "{name}: {}",
            err(&ended)
        );
        let call = r#"{"kind": "call", "call": 1, "do": "ask.confirm", "with": {"text": "Go?"}}"#;
        assert_eq!(heard[1], call, "{name}");
    }
}

#[test]
fn a_call_of_the_source_gives_what_the_source_says_of_it() {
    let scratch = Scratch::new("calls");
    let rules = r#"on tick when event.n == 1 {
  note.count as count
  note.add f"counted {count + 1}" as added
  out.print f"added: {json.text(added)}"
}

on tick mode restart when event.n == 2 {
  note.add "again"
  out.print "added again"
}

on tick when event.n == 3 {
  note.add "to nobody" else {
    out.print f"{failed.code}: {failed.message}"
  }
  note.add "to nobody" else {
    out.print f"{failed.code}: {failed.message}"
  }
}
"#;
    let steps = format!(
        r#"{HELLO}hear
say '{{"kind": "event", "name": "tick", "fields": {{"n": 1}}}}'
hear
say '{{"kind": "done", "call": 1, "gives": 41}}'
hear
say '{{"kind": "done", "call": 2}}'
say '{{"kind": "event", "name": "tick", "fields": {{"n": 2}}}}'
hear
say '{{"kind": "event", "name": "tick", "fields": {{"n": 2}}}}'
hear
say '{{"kind": "done", "call": 3}}'
say '{{"kind": "done", "call": 4}}'
say '{{"kind": "done", "call": 4}}'
say '{{"kind": "event", "name": "tick", "fields": {{"n": 3}}}}'
hear
rest
"#
    );
    let (ended, heard) = spoken(&scratch, &["--trace"], rules, GUARD, &steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(
        heard[1..],
        [
            // A call of a run that an event without an `event` set off names none.
            r#"{"kind": "call", "call": 1, "do": "note.count", "with": {}}"#,
            r#"{"kind": "call", "call": 2, "do": "note.add", "with": {"text": "counted 42"}}"#,
            r#"{"kind": "call", "call": 3, "do": "note.add", "with": {"text": "again"}}"#,
            r#"{"kind": "call", "call": 4, "do": "note.add", "with": {"text": "again"}}"#,
            r#"{"kind": "call", "call": 5, "do": "note.add", "with": {"text": "to nobody"}}"#,
        ]
    );
    assert_eq!(
        out(&ended),
        concat!(
            // Without `gives`, a call gives `none`.
            "added: null\n",
            // The run of the first event was ended before the source said what
            // became of its call: that is passed over, and nothing is told of it.
            "added again\n",
            // A call that waits when the output of the source ends fails, and so
            // does one that is made after it.
            "refused: the output of the source ended before it said what became of the call\n",
            "refused: the output of the source has ended: it can say nothing of a call of `note.add`\n",
        )
    );
    // With --trace, a call of the source is printed as each other call is.
    let told = err(&ended);
    let told: Vec<&str> = told
        .lines()
        .map(|line| {
            line.rsplit_once("rules.cotl:")
                .map_or(line, |(_, rest)| rest)
        })
        .collect();
    assert_eq!(
        told[..3],
        ["1: on tick", "2: note.count", "3: note.add \"counted 42\""]
    );
    // The run goes on in its next turn, which may come after the next event of
    // the source was looked at.
    assert!(told.contains(&"4: out.print \"added: null\""), "{told:?}");
    // Nothing is told of the call whose run was ended, nor of what the source said
    // of a call twice.
    assert!(!err(&ended).contains("cotl serve:"), "{}", err(&ended));
}

#[test]
fn the_source_is_listened_to_while_the_host_ends_at_a_signal() {
    let scratch = Scratch::new("ends");
    let rules = r#"on tick {
  defer {
    note.add "bye" as said
    out.print f"the source said {said}"
  }
  note.add "ready"
  wait 30s
}

on tool.use => allow()
"#;
    // The host is asked to end when the source has heard the first call. The
    // source then hears the call of the deferred step. An event that it says now
    // is refused, and answered with nothing. When its input ends, it ends.
    let steps = format!(
        r#"{HELLO}hear
say '{{"kind": "event", "name": "tick"}}'
hear
say '{{"kind": "done", "call": 1}}'
hear
say '{{"kind": "event", "event": 5, "name": "tool.use"}}'
hear
say '{{"kind": "done", "call": 2, "gives": "farewell"}}'
rest
sleep 0.5
printf 'the input ended\n' >> "$heard"
"#
    );
    let (ended, heard, took) = signalled(&scratch, rules, GUARD, &steps, 2);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(
        heard[1..],
        [
            r#"{"kind": "call", "call": 1, "do": "note.add", "with": {"text": "ready"}}"#,
            r#"{"kind": "call", "call": 2, "do": "note.add", "with": {"text": "bye"}}"#,
            r#"{"kind": "answer", "event": 5, "refused": true}"#,
            // The source ended by the end of its input, and had its while to do
            // so: a signal at once would have ended it before it wrote this.
            "the input ended",
        ]
    );
    assert_eq!(out(&ended), "the source said farewell\n");
    assert_eq!(err(&ended), "");
    // The host did not wait for the time after which it sends a signal.
    assert!(took < Duration::from_secs(4), "{took:?}");
}
#[test]
fn a_source_that_does_not_end_at_the_end_of_its_input_is_ended() {
    let scratch = Scratch::new("stays");
    let rules = "on tick {\n  note.add \"ready\"\n}\n";
    // The source reads to the end of its input, and then stays in a program of its
    // group. The host is asked to end when the source has heard the call.
    let long = own_time(23);
    let steps = format!(
        r#"{HELLO}hear
say '{{"kind": "event", "name": "tick"}}'
hear
while IFS= read -r line; do :; done
printf 'the input ended\n' >> "$heard"
sleep {long}
"#
    );
    let (ended, heard, took) = signalled(&scratch, rules, GUARD, &steps, 2);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    // Its input was closed, and it was not ended then.
    assert_eq!(heard.len(), 3);
    assert_eq!(heard[2], "the input ended");
    assert_eq!(out(&ended), "");
    // TERM is sent to its group five seconds after.
    assert!(
        took >= Duration::from_secs(5) && took < Duration::from_secs(9),
        "{took:?}"
    );
    assert_eq!(running_as(&format!("sleep {long}")), "");
}
#[test]
fn a_value_of_another_type_than_the_pack_says_fails_where_a_rule_uses_it() {
    let scratch = Scratch::new("typed");
    let pack = r#"{
  "pack": "typed",
  "version": 1,
  "actions": [{"name": "note.count", "gives": {"type": "integer"}}],
  "events": [
    {"name": "tool.use",
     "fields": {"type": "object", "properties": {"tool": {"type": "string"}}, "required": ["tool"]},
     "answers": [{"name": "allow"}], "combine": ["allow"]}
  ]
}"#;
    let rules = r#"on tool.use when upper(event.tool) == "SHELL" {
  note.count as count
  out.print f"count {count + 1}"
  return allow()
}
"#;
    // The host does not hold what the source says to the types of its pack. A
    // field of another type, and one that is not there, fails the condition that
    // reads it, which then does not hold; and what a call gives fails the step
    // that uses it. Nothing is answered either time.
    let steps = r#"say '{"kind": "hello", "protocol": 0, "pack": "typed", "version": 1}'
hear
say '{"kind": "event", "event": 1, "name": "tool.use", "fields": {"tool": 5}}'
hear
say '{"kind": "event", "event": 2, "name": "tool.use"}'
hear
say '{"kind": "event", "event": 3, "name": "tool.use", "fields": {"tool": "shell"}}'
hear
say '{"kind": "done", "call": 1, "gives": "many"}'
hear
say '{"kind": "event", "event": 4, "name": "tool.use", "fields": {"tool": "shell"}}'
hear
say '{"kind": "done", "call": 2, "gives": 41}'
rest
"#;
    let (ended, heard) = spoken(&scratch, &[], rules, pack, steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(
        heard[1..],
        [
            r#"{"kind": "answer", "event": 1, "failed": 1}"#,
            r#"{"kind": "answer", "event": 2, "failed": 1}"#,
            r#"{"kind": "call", "call": 1, "do": "note.count", "with": {}, "event": 3}"#,
            r#"{"kind": "answer", "event": 3, "failed": 1}"#,
            r#"{"kind": "call", "call": 2, "do": "note.count", "with": {}, "event": 4}"#,
            r#"{"kind": "answer", "event": 4, "answer": "allow", "with": {}}"#,
        ]
    );
    assert_eq!(out(&ended), "count 42\n");
    let told = err(&ended);
    let told: Vec<&str> = told
        .lines()
        .map(|line| {
            line.rsplit_once("rules.cotl:")
                .map_or(line, |(_, rest)| rest)
        })
        .collect();
    assert_eq!(
        told,
        [
            "1: failed: wrong_kind: `upper` takes a text, and this is an int",
            "1: failed: not_there: the record has no field `tool`",
            "3: failed: wrong_kind: `+` takes two numbers, two texts, two lists or bytes on both sides, or a time or a duration and a duration: these are a text and an int",
        ]
    );
}

/// JSON has no times: a text is one where the pack says so, in an event, in what an
/// action gives, and in the event that `cotl try` is given.
#[test]
fn a_time_that_the_source_says_is_a_time_in_the_rule() {
    let scratch = Scratch::new("times");
    let pack = r#"{
  "pack": "timed",
  "version": 1,
  "actions": [{"name": "job.last", "effect": ["reads"], "gives": {"type": "array", "items":
    {"type": "object", "properties": {"ended": {"type": "string", "format": "date-time"}}}}}],
  "events": [{"name": "job.done", "fields": {"type": "object", "properties": {
    "at": {"type": ["string", "null"], "format": "date-time"}, "note": {"type": "string"}}}},
    {"name": "job.begun", "fields": {"type": "object", "properties": {"at": {"type": "string"}}}}]
}"#;
    let rules = r#"on job.done when event.at != none and event.at.hour == 9 {
  job.last as last
  out.print f"{event.at.minute} {event.note} {last[0].ended - event.at}"
}

on job.done when event.at == none {
  out.print "no time"
}
"#;
    let steps = r#"say '{"kind": "hello", "protocol": 0, "pack": "timed", "version": 1}'
hear
say '{"kind": "event", "name": "job.done", "fields": {"at": "2026-12-27T09:05:00Z", "note": "2026-12-27T09:05:00Z"}}'
hear
say '{"kind": "done", "call": 1, "gives": [{"ended": "2026-12-27T09:06:30Z"}]}'
say '{"kind": "event", "name": "job.done", "fields": {"at": null}}'
say '{"kind": "event", "name": "job.done", "fields": {"at": "soon"}}'
rest
"#;
    let (ended, heard) = spoken(&scratch, &[], rules, pack, steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(heard.len(), 2, "{heard:?}");
    let mut lines: Vec<String> = out(&ended).lines().map(str::to_owned).collect();
    lines.sort();
    assert_eq!(lines, ["5 2026-12-27T09:05:00Z 90s", "no time"]);
    // What says no time stays a text, and a field of it is an error where it is read.
    let told = err(&ended);
    assert_eq!(told.lines().count(), 1, "{told}");
    assert!(told.contains("1: failed: "), "{told}");

    let place = scratch.file(
        "place.json",
        r#"{"place": "short", "level": 2, "packs": ["clock", "env", "file", "files", "proc", "out", "script"],
            "only": ["out.*"], "units": 10000000, "calls": 10000, "parallel": 64}"#,
    );
    let words = |event: &str| {
        let at = format!("{}:1", scratch.path("rules.cotl"));
        let tried = cotl()
            .env("TZ", "UTC")
            .args(["try", &at, "--place", &place, "--pack"])
            .arg(scratch.path("pack.json"))
            .args(["--event", event])
            .args([
                "--assume",
                "job.last=[{ended: time.parse(\"2026-12-27T09:06:30Z\")}]",
            ])
            .ended();
        (tried.status.code(), out(&tried) + &err(&tried))
    };
    let (status, said) = words(r#"{"at": "2026-12-27T09:05:00Z", "note": "it"}"#);
    assert_eq!(status, Some(0), "{said}");
    assert!(said.contains("out.print \"5 it 90s\""), "{said}");
    let (status, said) = words(r#"{"at": "2026-12-27T10:05:00Z", "note": "it"}"#);
    assert_eq!(status, Some(1), "{said}");

    // Of two events of one rule it is that which sets it off: the first, or the one that
    // is named.
    let two = scratch.file(
        "two.cotl",
        "on job.done, job.begun {\n  out.print kind(event.at)\n}\n",
    );
    for (more, expected) in [
        (&[][..], "time"),
        (&["--assume", "event_name=\"job.done\""], "time"),
        (&["--assume", "event_name=\"job.begun\""], "text"),
    ] {
        let tried = cotl()
            .args(["try", &format!("{two}:1"), "--place", &place, "--pack"])
            .arg(scratch.path("pack.json"))
            .args(["--event", r#"{"at": "2026-12-27T09:05:00Z"}"#])
            .args(more)
            .ended();
        let said = out(&tried) + &err(&tried);
        assert!(
            said.contains(&format!("out.print \"{expected}\"")),
            "{more:?}\n{said}"
        );
    }
}

#[test]
fn a_run_that_is_ended_is_handed_nothing_of_what_it_gave_up() {
    let scratch = Scratch::new("stale");
    let rules = r#"on tick mode restart {
  defer {
    note.add "ending"
    out.print "the deferred step is done"
  }
  note.add "restart"
  out.print f"run {event.n} went on after its call"
}
"#;
    // The event that sets the rule off again, and what became of the call of the first
    // run, come in one write: the run has given the call up by then, is handed nothing
    // of it, and does its deferred step whole.
    let steps = format!(
        r#"{HELLO}hear
say '{{"kind": "event", "name": "tick", "fields": {{"n": 1}}}}'
hear
say2 '{{"kind": "event", "name": "tick", "fields": {{"n": 2}}}}' '{{"kind": "done", "call": 1}}'
hear
say '{{"kind": "done", "call": 2}}'
hear
say '{{"kind": "done", "call": 3}}'
hear
say '{{"kind": "done", "call": 4}}'
rest
"#
    );
    let (ended, heard) = spoken(&scratch, &[], rules, GUARD, &steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    let texts: Vec<&str> = heard[1..]
        .iter()
        .map(|line| {
            if line.contains("ending") {
                "ending"
            } else {
                "restart"
            }
        })
        .collect();
    assert_eq!(texts, ["restart", "ending", "restart", "ending"]);
    assert_eq!(
        out(&ended),
        "the deferred step is done\nrun 2 went on after its call\nthe deferred step is done\n"
    );
    assert_eq!(err(&ended), "");
}

#[test]
fn what_the_source_says_is_taken_in_the_order_in_which_it_was_said() {
    let scratch = Scratch::new("order");
    let rules = r#"on tick mode restart {
  defer {
    out.print f"run {event.n} ends"
  }
  note.add "asked"
  out.print f"run {event.n} went on after its call"
}
"#;
    // What became of the call of the first run comes before the event that sets the rule
    // off again, both in one write: the run goes on after its call, and has ended when
    // the event is looked at.
    let steps = format!(
        r#"{HELLO}hear
say '{{"kind": "event", "name": "tick", "fields": {{"n": 1}}}}'
hear
say2 '{{"kind": "done", "call": 1}}' '{{"kind": "event", "name": "tick", "fields": {{"n": 2}}}}'
hear
say '{{"kind": "done", "call": 2}}'
rest
"#
    );
    let (ended, _) = spoken(&scratch, &[], rules, GUARD, &steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    let went = |n: u32| format!("run {n} went on after its call\nrun {n} ends\n");
    assert_eq!(out(&ended), went(1) + &went(2));
}

/// The answer to the call of a deferred step is the run's still where the loop
/// ends the run: it does that `defer` to its end. What became of the call, and the
/// event that sets the rule off again, come in one write, so the host has the
/// answer for the run when it ends the run.
#[test]
fn a_run_that_is_ended_is_handed_what_its_deferred_step_asked() {
    let scratch = Scratch::new("kept");
    let rules = r#"on tick mode restart {
  defer {
    note.add "farewell"
    out.print f"run {event.n} said farewell"
  }
  out.print f"run {event.n} begins"
}
"#;
    let steps = format!(
        r#"{HELLO}hear
say '{{"kind": "event", "name": "tick", "fields": {{"n": 1}}}}'
hear
say2 '{{"kind": "done", "call": 1}}' '{{"kind": "event", "name": "tick", "fields": {{"n": 2}}}}'
hear
say '{{"kind": "done", "call": 2}}'
rest
"#
    );
    let (ended, heard) = spoken(&scratch, &[], rules, GUARD, &steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(heard.len(), 3, "{heard:#?}");
    assert_eq!(
        out(&ended),
        "run 1 begins\nrun 1 said farewell\nrun 2 begins\nrun 2 said farewell\n"
    );
    assert_eq!(err(&ended), "");
}

#[test]
fn a_deferred_call_that_is_refused_ends_no_host() {
    let scratch = Scratch::new("refused");
    let rules = r#"on tick {
  defer {
    note.add "bye" else {
      out.print f"{failed.code}: {failed.message}"
    }
  }
  note.add "ready"
  wait 30s
}
"#;
    // The output of the source ends while the run waits for a time. The run is
    // ended as stopped, and the call of its deferred step is refused by the host.
    let steps = format!(
        r#"{HELLO}hear
say '{{"kind": "event", "name": "tick"}}'
hear
say '{{"kind": "done", "call": 1}}'
rest
"#
    );
    let (ended, heard) = spoken(&scratch, &[], rules, GUARD, &steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(heard.len(), 2);
    assert_eq!(
        out(&ended),
        "refused: the output of the source has ended: it can say nothing of a call of `note.add`\n"
    );
    assert_eq!(err(&ended), "");

    // The host is asked to end, and the source itself refuses the deferred call.
    let steps = format!(
        r#"{HELLO}hear
say '{{"kind": "event", "name": "tick"}}'
hear
say '{{"kind": "done", "call": 1}}'
hear
say '{{"kind": "failed", "call": 2, "code": "refused", "message": "no more notes"}}'
rest
"#
    );
    std::fs::remove_file(scratch.path("heard")).expect("what the source heard before");
    let (ended, heard, _) = signalled(&scratch, rules, GUARD, &steps, 2);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(heard.len(), 3);
    assert_eq!(out(&ended), "refused: no more notes\n");
    assert_eq!(err(&ended), "");
}

#[test]
fn a_source_that_says_its_events_and_goes_is_served() {
    let scratch = Scratch::new("gone");
    let rules = "on tick {\n  out.print \"set off\"\n}\n";
    // The source reads nothing, and may have gone when the host writes the
    // watches: it is told nothing then, and what it wrote is taken.
    let steps = format!("{HELLO}say '{{\"kind\": \"event\", \"name\": \"tick\"}}'\n");
    for _ in 0..20 {
        let (ended, heard) = spoken(&scratch, &[], rules, GUARD, &steps);
        assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
        assert!(heard.is_empty());
        assert_eq!(out(&ended), "set off\n");
        assert_eq!(err(&ended), "");
    }
}

#[test]
fn a_call_that_the_source_was_not_told_fails_when_its_input_is_closed() {
    let scratch = Scratch::new("untold");
    let rules = r#"on tick mode parallel 400 when event.n >= 0 {
  note.add event.pad else {
    out.print f"{event.n}: {failed.code}: {failed.message}"
    return none
  }
  out.print f"{event.n}: done"
}

on tick when event.n < 0 {
  note.add "the last" else {
    file.write event.path text="over"
  }
}
"#;
    let place = scratch.file(
        "place.json",
        r#"{"place": "short", "level": 2, "packs": ["clock", "env", "file", "files", "proc", "out", "script"],
            "only": ["out.*", "file.write"], "units": 10000000, "calls": 10000, "parallel": 64,
            "limits": {"text": 20000, "list": 1000}}"#,
    );
    // Three hundred events, each with a call of a thousand bytes, and the source
    // reads nothing: the pipe takes some of the calls, some wait in the host, and
    // then the host closes the input. The call of one more event fails at once,
    // and its rule writes a file. The source then reads what the pipe holds, and
    // says of each call that came whole that it is done.
    let over = scratch.path("over");
    assert!(!over.contains(['\'', '"', '\\']), "{over}");
    let steps = format!(
        r#"{HELLO}pad=$(printf '%01000d' 0)
n=0
while [ $n -lt 300 ]; do
  say "{{\"kind\": \"event\", \"name\": \"tick\", \"fields\": {{\"n\": $n, \"pad\": \"$pad\"}}}}"
  n=$((n + 1))
done
say '{{"kind": "event", "name": "tick", "fields": {{"n": -1, "path": "{over}"}}}}'
while [ ! -e '{over}' ]; do sleep 0.05; done
while IFS= read -r line; do
  case "$line" in
    *'"kind": "call"'*)
      call=${{line#*\"call\": }}
      say "{{\"kind\": \"done\", \"call\": ${{call%%,*}}}}"
      ;;
  esac
done
"#
    );
    let (ended, _) = spoken(&scratch, &["--place", &place], rules, GUARD, &steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(
        err(&ended),
        "cotl serve: the source does not read what the host says: its input is closed\n"
    );
    // Each run ended, and each says how: the call was done, the source could be
    // told no more, or the call had waited in the host and never came to the
    // source. None waited for the end of the source's output.
    let printed = out(&ended);
    let mut ended_as = [0usize; 3];
    let mut numbers: Vec<usize> = Vec::new();
    for line in printed.lines() {
        let (number, how) = line
            .split_once(": ")
            .expect("a number and how the run ended");
        numbers.push(number.parse().expect("the number of an event"));
        let which = match how {
            "done" => 0,
            "refused: the source can be told no call of `note.add`: it reads its input no more" => {
                1
            }
            "refused: the source was not told the call: its input was closed before it took the line" => {
                2
            }
            other => panic!("{other}"),
        };
        ended_as[which] += 1;
    }
    numbers.sort_unstable();
    assert_eq!(numbers, (0..300).collect::<Vec<usize>>());
    assert!(ended_as.iter().all(|runs| *runs > 0), "{ended_as:?}");
}

#[test]
fn an_event_that_passes_a_limit_of_the_place_is_answered_with_nothing() {
    let scratch = Scratch::new("limit");
    let rules = "on tool.use => allow()\n";
    let place = scratch.file(
        "place.json",
        r#"{"place": "short", "level": 2, "packs": ["clock", "env", "file", "files", "proc", "out", "script"],
            "only": ["out.*"], "units": 10000000, "calls": 10000, "parallel": 64,
            "limits": {"text": 20000, "list": 1000}}"#,
    );
    // An event whose fields hold a list of 1,200 elements, at a place whose lists
    // hold a thousand: it is refused, and answered with nothing. An event whose
    // line is longer than a text of the place is not read at all, and has no
    // answer.
    let steps = format!(
        r#"{HELLO}hear
list=$(n=0; while [ $n -lt 1199 ]; do printf '1,'; n=$((n + 1)); done; printf '1')
say "{{\"kind\": \"event\", \"event\": 1, \"name\": \"tool.use\", \"fields\": {{\"l\": [$list]}}}}"
hear
pad=$(printf '%021000d' 0)
say "{{\"kind\": \"event\", \"event\": 2, \"name\": \"tool.use\", \"fields\": {{\"pad\": \"$pad\"}}}}"
say '{{"kind": "event", "event": 3, "name": "tool.use"}}'
hear
rest
"#
    );
    let (ended, heard) = spoken(&scratch, &["--place", &place], rules, GUARD, &steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(
        heard[1..],
        [
            r#"{"kind": "answer", "event": 1, "refused": true}"#,
            r#"{"kind": "answer", "event": 3, "answer": "allow", "with": {}}"#,
        ]
    );
    let told = err(&ended);
    let told: Vec<&str> = told.lines().collect();
    assert_eq!(told.len(), 2, "{told:?}");
    assert_eq!(
        told[0],
        "cotl serve: a line of the source is passed over: the line passes a limit of the place: 1200 elements are over the limit of 1000"
    );
    assert!(
        told[1].starts_with("cotl serve: a line of the source is no event: limit: "),
        "{told:?}"
    );
}

#[test]
fn an_answer_of_the_source_that_passes_a_limit_fails_its_call() {
    let scratch = Scratch::new("done-limit");
    let rules = r#"on tick when event.n == 1 {
  defer { out.print "after one" }
  note.count as count
}

on tick when event.n == 2 {
  defer { out.print "after two" }
  note.count as count
}

on tick when event.n == 3 {
  note.count as count
  out.print f"three: {count}"
}
"#;
    let place = scratch.file(
        "place.json",
        r#"{"place": "short", "level": 2, "packs": ["out"],
            "units": 10000000, "calls": 10000, "parallel": 64,
            "limits": {"text": 20000, "list": 1000}}"#,
    );
    // One that holds a list of 1,200 elements, at a place whose lists hold a thousand,
    // and one whose line is longer than a text of the place. Each names its call, and
    // the third call, which waits beside the second, is answered.
    let steps = format!(
        r#"{HELLO}hear
say '{{"kind": "event", "name": "tick", "fields": {{"n": 1}}}}'
hear
list=$(n=0; while [ $n -lt 1199 ]; do printf '1,'; n=$((n + 1)); done; printf '1')
say "{{\"kind\": \"done\", \"call\": 1, \"gives\": [$list]}}"
say '{{"kind": "event", "name": "tick", "fields": {{"n": 2}}}}'
hear
say '{{"kind": "event", "name": "tick", "fields": {{"n": 3}}}}'
hear
pad=$(printf '%021000d' 0)
say "{{\"kind\": \"done\", \"call\": 2, \"gives\": \"$pad\"}}"
say '{{"kind": "done", "call": 3, "gives": 3}}'
rest
"#
    );
    let (ended, _) = spoken(&scratch, &["--place", &place], rules, GUARD, &steps);
    let printed = out(&ended);
    let mut lines: Vec<&str> = printed.lines().collect();
    lines.sort_unstable();
    assert_eq!(
        lines,
        ["after one", "after two", "three: 3"],
        "{}",
        err(&ended)
    );
    let told = err(&ended);
    assert!(
        told.contains("limit: the source: the line passes a limit of the place: 1200 elements"),
        "{told}"
    );
    assert!(
        told.contains("limit: the source: a line of what the program wrote is longer than a text may be here, 20000 bytes, and what it says is lost"),
        "{told}"
    );
    assert!(!told.contains("refused"), "{told}");
}

#[test]
fn a_source_that_ended_is_over_whoever_holds_its_output() {
    let scratch = Scratch::new("left");
    let rules = "on tick {\n  note.count as count else {\n    out.print failed.code\n  }\n}\n";
    // What the source started holds the pipe for longer than the test waits.
    let steps = format!(
        r#"{HELLO}hear
say '{{"kind": "event", "name": "tick"}}'
hear
sleep 300 &
exit 0
"#
    );
    let (ended, _) = spoken(&scratch, &[], rules, GUARD, &steps);
    assert_eq!(out(&ended), "refused\n", "{}", err(&ended));
}

#[test]
fn a_source_that_writes_on_its_way_out_is_not_held() {
    let scratch = Scratch::new("writes");
    let rules = "on tick {\n  note.add \"ready\"\n}\n";
    // The source reads to the end of its input, and then writes more than a pipe
    // holds before it ends. The host reads what it writes and lets it go, so the
    // source ends by itself, and is sent no signal.
    let steps = format!(
        r#"{HELLO}hear
say '{{"kind": "event", "name": "tick"}}'
hear
while IFS= read -r line; do :; done
pad=$(printf '%01000d' 0)
n=0
while [ $n -lt 300 ]; do
  say "$pad"
  n=$((n + 1))
done
printf 'ended by itself\n' >> "$heard"
"#
    );
    let (ended, heard, took) = signalled(&scratch, rules, GUARD, &steps, 2);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(heard.len(), 3, "{heard:?}");
    assert_eq!(heard[2], "ended by itself");
    assert_eq!(err(&ended), "");
    assert!(took < Duration::from_secs(4), "{took:?}");
}

#[test]
fn a_signal_before_the_hello_of_a_source_ends_the_host_with_nothing_said() {
    let scratch = Scratch::new("early");
    let rules = "on tick {\n  out.print \"set off\"\n}\n";
    // The source says that it is there, in the file of what it hears, and says no
    // `hello`: the host waits for one. It tidies up at TERM, as a program does.
    let steps = format!("{TIDIES}printf 'there\\n' >> \"$heard\"\n{TURNS}");
    let (ended, heard, took) = signalled(&scratch, rules, GUARD, &steps, 1);
    // A signal that ends the host is no failure of it, and no source was refused:
    // the status is 0, and the host says nothing. The source is ended as a program
    // is, well before the five seconds that a `hello` has.
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!((out(&ended).as_str(), err(&ended).as_str()), ("", ""));
    assert_eq!(heard, ["there", "tidied up"]);
    assert!(took < Duration::from_secs(4), "{took:?}");
}

#[test]
fn a_source_whose_hello_is_wrong_has_its_while_to_end() {
    let scratch = Scratch::new("tidy");
    let rules = "on tick {\n  out.print \"set off\"\n}\n";
    // The source tidies up at TERM, as a program does that made something for its
    // work. The host sends TERM and waits for the group to go: KILL comes only to
    // what is left after a while.
    let long = own_time(31);
    let hello = r#"say '{"kind": "hello", "protocol": 1, "pack": "guard", "version": 3}'"#;
    let steps = format!("{TIDIES}sleep {long} &\n{hello}\n{TURNS}");
    let (ended, heard) = spoken(&scratch, &[], rules, GUARD, &steps);
    assert_eq!(ended.status.code(), Some(2));
    assert_eq!(
        err(&ended),
        "cotl serve: the source: it speaks the protocol 1, and this host speaks 0\n"
    );
    assert_eq!(heard, ["tidied up"]);
    assert_eq!(running_as(&format!("sleep {long}")), "");
}

#[test]
fn the_tool_reads_at_the_place_of_a_file_with_the_pack_of_a_source() {
    let scratch = Scratch::new("tool");
    let rules = scratch.file(
        "rules.cotl",
        "on tool.use mode single {\n  note.add \"seen\"\n  return allow()\n}\n",
    );
    let pack = scratch.file("pack.json", GUARD);
    // A place of `cotl serve` with less than it has: as `cotl serve --place FILE
    // --pack FILE` takes the two, so do the tools that read a file.
    let place = scratch.file(
        "place.json",
        r#"{"place": "short", "level": 2, "packs": ["clock", "env", "file", "files", "proc", "out", "script"],
            "only": ["out.*"], "units": 10000000, "calls": 10000, "parallel": 64,
            "limits": {"text": 20000, "list": 1000}}"#,
    );
    let tool = |words: &[&str]| {
        let ended = cotl().args(words).ended();
        (ended.status.code(), out(&ended), err(&ended))
    };
    assert_eq!(
        tool(&["check", &rules, "--place", &place, "--pack", &pack]),
        (Some(0), "ok: 1 file\n".to_owned(), String::new())
    );
    let (status, listed, told) = tool(&["effects", &rules, "--place", &place, "--pack", &pack]);
    assert_eq!((status, told.as_str()), (Some(0), ""));
    assert!(listed.contains("note.add \"seen\""), "{listed}");
    let line = format!("{rules}:1");
    let (status, tried, told) = tool(&[
        "try", &line, "--place", &place, "--pack", &pack, "--event", "{}",
    ]);
    assert_eq!((status, told.as_str()), (Some(0), ""));
    assert!(tried.starts_with("on tool.use: set off\n"), "{tried}");
    // What the place does not mount is not there, as in the host.
    let more = scratch.file("more.cotl", "on tool.use {\n  proc.run [\"true\"]\n}\n");
    let (status, _, told) = tool(&["check", &more, "--place", &place, "--pack", &pack]);
    assert_eq!(status, Some(1), "{told}");
    // A place that mounts the one pack alone is read with that pack, as before.
    let alone = scratch.file(
        "alone.json",
        r#"{"place": "alone", "level": 2, "packs": ["guard"], "units": 1000000, "calls": 100}"#,
    );
    assert_eq!(
        tool(&["check", &rules, "--place", &alone, "--pack", &pack]),
        (Some(0), "ok: 1 file\n".to_owned(), String::new())
    );
}

#[test]
fn a_source_that_does_not_read_holds_no_run_back() {
    let scratch = Scratch::new("deaf");
    let rules = r#"on tool.use => allow()

on tick {
  note.add "to a source that does not read" else {
    out.print f"{failed.code}: {failed.message}"
  }
  file.write event.path text="over"
}
"#;
    // A place whose texts are short, so that little waits for the source.
    let place = scratch.file(
        "place.json",
        r#"{"place": "short", "level": 2, "packs": ["clock", "env", "file", "files", "proc", "out", "script"],
            "only": ["out.*", "file.write"], "units": 10000000, "calls": 10000, "parallel": 64,
            "limits": {"text": 20000, "list": 1000}}"#,
    );
    // Three thousand events that take an answer, and not one line is read: more
    // than a pipe and a text of the place hold. Then an event whose rule calls the
    // source, and writes a file when that has failed: the source stays until then,
    // so that the host finds a source which does not read, and not one that has
    // gone.
    let over = scratch.path("over");
    assert!(!over.contains(['\'', '"', '\\']), "{over}");
    let steps = format!(
        r#"{HELLO}n=0
while [ $n -lt 3000 ]; do
  say "{{\"kind\": \"event\", \"event\": $n, \"name\": \"tool.use\"}}"
  n=$((n + 1))
done
say '{{"kind": "event", "name": "tick", "fields": {{"path": "{over}"}}}}'
while [ ! -e '{over}' ]; do sleep 0.05; done
"#
    );
    let (ended, heard) = spoken(&scratch, &["--place", &place], rules, GUARD, &steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert!(heard.is_empty());
    assert_eq!(
        err(&ended),
        "cotl serve: the source does not read what the host says: its input is closed\n"
    );
    assert_eq!(
        out(&ended),
        "refused: the source can be told no call of `note.add`: it reads its input no more\n"
    );
}

#[test]
fn a_host_that_works_its_runs_out_prints_each_call_and_each_answer() {
    let scratch = Scratch::new("dry");
    let rules = r#"on tool.use when event.command == "git push" {
  defer { note.add "after" }
  note.add "seen"
  note.count as count
  proc.run ["touch", path.join([script.dir, "done"])]
  wait 1h
  return deny(f"not on main, {count ?? "nothing"} counted")
}

on tick every 1h when true {
  out.print "again"
}
"#;
    let steps = format!(
        r#"{HELLO}hear
say '{{"kind": "event", "event": "a1", "name": "tool.use", "fields": {{"command": "git push"}}}}'
hear
say '{{"kind": "event", "name": "tick", "fields": {{}}}}'
rest
"#
    );
    let began = Instant::now();
    let (ended, heard) = spoken(&scratch, &["--dry-run"], rules, GUARD, &steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(err(&ended), "");
    // The source is told the watches, and that nothing was answered: no call is said
    // to it, and it does what it does where no rule answers.
    assert_eq!(heard.len(), 2, "{heard:#?}");
    assert!(heard[0].starts_with(r#"{"kind": "watches""#), "{heard:#?}");
    assert_eq!(heard[1], r#"{"kind": "answer", "event": "a1"}"#);
    // Each call is printed as a file writes it, with its line, and gives `none`; no
    // time is waited; the answer is printed as the line that a host which does its
    // runs says to the source; and the steps of an `every` are worked out once.
    let said = out(&ended);
    let lines: Vec<&str> = said
        .lines()
        .map(|line| {
            line.rsplit_once("rules.cotl:")
                .map_or(line, |(_, rest)| rest)
        })
        .collect();
    let done = scratch.path("done");
    assert_eq!(
        lines,
        [
            "3: note.add \"seen\"",
            "4: note.count",
            &format!("5: proc.run [\"touch\", \"{done}\"]"),
            "2: note.add \"after\"",
            r#"{"kind": "answer", "event": "a1", "answer": "deny", "with": {"text": "not on main, nothing counted"}}"#,
            "11: out.print \"again\"",
        ],
        "{said}"
    );
    // Nothing was done.
    assert!(!std::path::Path::new(&done).exists());
    assert!(began.elapsed() < Duration::from_secs(30));
}

#[test]
fn a_run_that_is_worked_out_ends_at_an_action_that_never_gives() {
    let scratch = Scratch::new("never");
    // A pack whose `note.stop` gives `false`: every use of it fails, for good.
    let pack = r#"{
  "pack": "guard",
  "version": 3,
  "actions": [
    {"name": "note.add", "main": "text", "effect": ["writes"],
     "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}},
    {"name": "note.stop", "main": "text", "gives": false,
     "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}
  ],
  "events": [
    {"name": "tool.use", "within": 3, "fields": {"type": "object"},
     "answers": [{"name": "allow"}], "combine": ["allow"]},
    {"name": "tick", "fields": {"type": "object"}}
  ]
}"#;
    let rules = r#"on tool.use {
  note.add "before"
  note.stop "no further"
  note.add "never"
  return allow()
}

on tick {
  note.stop "ends here" else {
    note.add f"{failed.code}: {failed.message}, {failed.final}"
  }
  note.add "after the else"
}
"#;
    let steps = format!(
        r#"{HELLO}hear
say '{{"kind": "event", "event": "a1", "name": "tool.use", "fields": {{}}}}'
hear
say '{{"kind": "event", "name": "tick", "fields": {{}}}}'
rest
"#
    );
    let (ended, heard) = spoken(&scratch, &["--dry-run"], rules, pack, &steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    // What this host would have said is printed, and the source hears that no rule answered.
    assert_eq!(heard[1], r#"{"kind": "answer", "event": "a1"}"#);
    // The use is printed, and the run ends there as failed, as an example and a
    // trial end (RFC 0017, "Packs"): the step after it is not worked out. With an
    // `else`, `failed` is what such an action leaves, and the run goes on.
    let said = out(&ended);
    let lines: Vec<&str> = said
        .lines()
        .map(|line| {
            line.rsplit_once("rules.cotl:")
                .map_or(line, |(_, rest)| rest)
        })
        .collect();
    assert_eq!(
        lines,
        [
            "2: note.add \"before\"",
            "3: note.stop \"no further\"",
            r#"{"kind": "answer", "event": "a1", "failed": 1}"#,
            "9: note.stop \"ends here\"",
            "10: note.add \"failed: ends here, true\"",
            "12: note.add \"after the else\"",
        ],
        "{said}"
    );
    let told = err(&ended);
    assert!(
        told.ends_with("rules.cotl:3: failed: failed: no further\n"),
        "{told}"
    );
    assert_eq!(told.lines().count(), 1, "{told}");
}

#[test]
fn with_json_a_run_that_failed_says_what_the_source_calls_its_event() {
    let scratch = Scratch::new("json");
    let rules = "on tool.use {\n  proc.run [\"false\"]\n}\n";
    let steps = format!(
        r#"{HELLO}hear
say '{{"kind": "event", "event": "a1", "name": "tool.use", "fields": {{}}}}'
hear
say 'no line of the protocol'
rest
"#
    );
    let (ended, heard) = spoken(&scratch, &["--json"], rules, GUARD, &steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(heard[1], r#"{"kind": "answer", "event": "a1"}"#);
    let said = err(&ended);
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(lines.len(), 2, "{said}");
    let file = scratch.path("rules.cotl");
    let failed = format!(
        r#"{{"kind": "run", "file": "{file}", "line": 2, "event": "a1", "ended": "failed", "code": ""#
    );
    assert!(lines[0].starts_with(&failed), "{said}");
    // A line that the host passes over is something of the host.
    assert!(
        lines[1]
            .starts_with(r#"{"kind": "host", "message": "a line of the source is passed over: "#),
        "{said}"
    );
}

/// A camera: an event with bytes that is answered with bytes, and an action that takes some
/// and gives some.
const CAM: &str = r#"{
  "pack": "cam",
  "version": 1,
  "actions": [
    {"name": "cam.show", "main": "image",
     "params": {"type": "object", "properties": {"image": {"type": "string", "contentEncoding": "base64"}}, "required": ["image"]},
     "gives": {"type": "object", "properties": {"back": {"type": "string", "contentEncoding": "base64"}}}}
  ],
  "events": [
    {"name": "cam.frame",
     "fields": {"type": "object", "properties": {"image": {"type": "string", "contentEncoding": "base64"}, "said": {"type": "string"}}},
     "answers": [{"name": "keep", "main": "thumb",
       "params": {"type": "object", "properties": {"thumb": {"type": "string", "contentEncoding": "base64"}}, "required": ["thumb"]}}]}
  ]
}"#;

const CAM_RULES: &str = r#"on cam.frame {
  out.print f"{len(event.image)} {hex.encode(event.image)}"
  cam.show event.image as shown
  out.print f"{hex.encode(shown.back)}"
  return keep(shown.back)
}
"#;

/// What a source does more where bytes stand behind a line: it writes so many of them down.
const TAKES: &str = r#"takes() { printf ' %s\n' "$(dd bs=1 count="$1" 2> /dev/null | od -An -v -tx1 | xargs)" >> "$heard"; }
"#;

/// Bytes go behind the line as they are where the source said that it can write them: from
/// the source, and to it, the line feed and what looks like a line among them.
#[test]
fn bytes_go_behind_a_line_where_the_source_says_that_it_can() {
    let scratch = Scratch::new("raw");
    let steps = TAKES.to_owned()
        + r#"say '{"kind": "hello", "protocol": 0, "pack": "cam", "version": 1, "bytes": true}'
hear
say '{"kind": "event", "event": 1, "name": "cam.frame", "fields": {"image": {"$at": 0}, "said": "x"}, "bytes": [5]}'
printf '{}\n\377\000'
hear; takes 5
say '{"kind": "done", "call": 1, "gives": {"back": {"$at": 0}}, "bytes": [2]}'
printf '\n\n'
hear; takes 2
say '{"kind": "event", "event": 2, "name": "cam.frame", "fields": {"image": {"$at": 0}}, "bytes": [0]}'
hear
say '{"kind": "done", "call": 2, "gives": {"back": "AQI="}}'
hear; takes 2
rest
"#;
    let file = scratch.path("made.jsonl");
    let (ended, heard) = spoken(&scratch, &["--record", &file], CAM_RULES, CAM, &steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(
        heard,
        [
            r#"{"kind": "watches", "watches": [{"watch": 1, "name": "cam.frame"}], "bytes": true, "limits": {"text": 67108864}}"#,
            r#"{"kind": "call", "call": 1, "do": "cam.show", "with": {"image": {"$at": 0}}, "event": 1, "bytes": [5]}"#,
            " 7b 7d 0a ff 00",
            r#"{"kind": "answer", "event": 1, "answer": "keep", "with": {"thumb": {"$at": 0}}, "bytes": [2]}"#,
            " 0a 0a",
            r#"{"kind": "call", "call": 2, "do": "cam.show", "with": {"image": {"$at": 0}}, "event": 2, "bytes": [0]}"#,
            r#"{"kind": "answer", "event": 2, "answer": "keep", "with": {"thumb": {"$at": 0}}, "bytes": [2]}"#,
            " 01 02",
        ]
    );
    let printed = "5 7b7d0aff00\n0a0a\n0 \n0102\n";
    assert_eq!((out(&ended).as_str(), err(&ended).as_str()), (printed, ""));
    // A recording is lines of JSON as ever: it has the bytes as their text, and plays them.
    let made = std::fs::read_to_string(&file).expect("the recording");
    assert!(
        made.contains(r#""image": {"$bytes": "e30K/wA="}"#) && !made.contains("$at"),
        "{made}"
    );
    let (rules, pack) = (scratch.path("rules.cotl"), scratch.path("pack.json"));
    let played = cotl()
        .args([
            "try", "--place", "serve", "--pack", &pack, "--events", &file, &rules,
        ])
        .ended();
    assert_eq!(played.status.code(), Some(0), "{}", out(&played));
    for line in printed.lines() {
        assert!(out(&played).contains(line), "{line}: {}", out(&played));
    }
}

/// The bytes of the transcript are written in words there, those of each side alike.
#[test]
fn the_transcript_of_bytes_behind_the_lines_is_played() {
    let scratch = Scratch::new("raw-transcript");
    let lines = transcript("\"name\": \"cam.frame\"");
    assert_eq!(lines.len(), 5);
    let mut steps = TAKES.to_owned();
    for line in &lines {
        steps += &played(std::slice::from_ref(line));
        if line.1.contains("\"bytes\": [4]") {
            steps += if line.0 {
                "printf '\\211PNG'\n"
            } else {
                "takes 4\n"
            };
        }
    }
    let rules = "on cam.frame {\n  cam.show event.image\n  out.print hex.encode(event.image)\n}\n";
    let (ended, heard) = spoken(&scratch, &[], rules, CAM, &(steps + "rest\n"));
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    let mut wanted = of_host(&lines);
    wanted.push(" 89 50 4e 47".to_owned());
    // No rule answers the event of this pack, which the transcript has nothing of.
    wanted.push(r#"{"kind": "answer", "event": 1}"#.to_owned());
    assert_eq!(heard, wanted);
    assert_eq!(
        (out(&ended).as_str(), err(&ended).as_str()),
        ("89504e47\n", "")
    );
}

#[test]
fn the_transcript_of_the_source_for_http_is_played() {
    let scratch = Scratch::new("http-transcript");
    let lines = transcript("\"pack\": \"http_server\"");
    assert_eq!(lines.len(), 6);
    let all = blocks();
    let rules = all
        .iter()
        .find(|block| block.contains("on http_server.request") && !block.contains("source  {"))
        .expect("the rules of the service");
    // The pack lies here under the name that the other tests give theirs.
    let rules = rules.replace("http_server.json", "pack.json");
    let pack = include_str!("../../http-server/pack.json");
    let steps = played(&lines) + "rest\n";
    let (ended, heard) = spoken(&scratch, &[], &rules, pack, &steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(heard, of_host(&lines));
}

/// The word of the source is what counts. Without it `bytes` is a field like another that
/// this host does not know, and what follows is read as lines.
#[test]
fn without_the_word_of_the_source_bytes_are_their_text() {
    let scratch = Scratch::new("no-raw");
    let steps = r#"say '{"kind": "hello", "protocol": 0, "pack": "cam", "version": 1, "bytes": "yes"}'
hear
say '{"kind": "event", "event": 1, "name": "cam.frame", "fields": {"image": "AQI="}, "bytes": [2]}'
printf '\001\n'
hear
say '{"kind": "done", "call": 1, "gives": {"back": "AwQ="}}'
hear
say '{"kind": "event", "event": 2, "name": "cam.frame", "fields": {"image": {"$at": 0}}}'
rest
"#;
    let (ended, heard) = spoken(&scratch, &[], CAM_RULES, CAM, steps);
    assert_eq!(
        heard[..3],
        [
            r#"{"kind": "watches", "watches": [{"watch": 1, "name": "cam.frame"}]}"#,
            r#"{"kind": "call", "call": 1, "do": "cam.show", "with": {"image": "AQI="}, "event": 1}"#,
            r#"{"kind": "answer", "event": 1, "answer": "keep", "with": {"thumb": "AwQ="}}"#,
        ]
    );
    assert_eq!(out(&ended), "2 0102\n0304\n");
    let told = err(&ended);
    assert!(told.lines().count() == 2, "{told}");
    assert!(told.contains("no JSON"), "{told}");
}

/// A piece that is not there and bytes that pass the limit: the event is refused, the call
/// fails, and the line behind the bytes is heard. One that no value names is passed over.
#[test]
fn bytes_that_do_not_fit_their_line_lose_that_line_alone() {
    let scratch = Scratch::new("raw-wrong");
    let event = |id: u32, fields: &str, bytes: &str| {
        format!(
            "say '{{\"kind\": \"event\", \"event\": {id}, \"name\": \"cam.frame\", \"fields\": {fields}, \"bytes\": {bytes}}}'\n"
        )
    };
    let steps = [
        TAKES,
        r#"say '{"kind": "hello", "protocol": 0, "pack": "cam", "version": 1, "bytes": true}'
hear
"#,
        &event(1, r#"{"image": {"$at": 1}}"#, "[1]"),
        "printf a; hear\n",
        &event(2, r#"{"image": "AQI="}"#, "[1]"),
        "printf a; hear; takes 2\n",
        "say '{\"kind\": \"done\", \"call\": 1, \"gives\": {\"back\": {\"$at\": 1}}, \"bytes\": [1]}'\n",
        "printf a; hear\n",
        &event(3, r#"{"image": {"$at": 0}}"#, "[67108865]"),
        "head -c 67108865 /dev/zero; hear\n",
        &event(4, r#"{"image": {"$at": 0}}"#, "[1]"),
        "printf a; hear; takes 1\n",
        "say '{\"kind\": \"done\", \"call\": 2, \"gives\": {\"back\": {\"$at\": 0}}, \"bytes\": [67108865]}'\n",
        "head -c 67108865 /dev/zero; hear\n",
        "rest\n",
    ]
    .concat();
    let (ended, heard) = spoken(&scratch, &[], CAM_RULES, CAM, &steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(
        heard[1..],
        [
            r#"{"kind": "answer", "event": 1, "refused": true}"#,
            r#"{"kind": "call", "call": 1, "do": "cam.show", "with": {"image": {"$at": 0}}, "event": 2, "bytes": [2]}"#,
            " 01 02",
            r#"{"kind": "answer", "event": 2, "failed": 1}"#,
            r#"{"kind": "answer", "event": 3, "refused": true}"#,
            r#"{"kind": "call", "call": 2, "do": "cam.show", "with": {"image": {"$at": 0}}, "event": 4, "bytes": [1]}"#,
            " 61",
            r#"{"kind": "answer", "event": 4, "failed": 1}"#,
        ]
    );
    let told = err(&ended);
    let told: Vec<&str> = told.lines().collect();
    let of_the_piece = "is the piece 1 of the bytes, counted from 0, and 1 piece came";
    let over =
        "the bytes behind the line are 67108865, and a text of the place has at most 67108864";
    assert_eq!(told.len(), 4, "{told:#?}");
    assert_eq!(
        told[0],
        format!(
            "cotl serve: an event `cam.frame` of the source is refused: `image` {of_the_piece}"
        )
    );
    assert!(
        told[1].ends_with(&format!("failed: bad_input: `back` {of_the_piece}")),
        "{told:#?}"
    );
    assert_eq!(
        told[2],
        format!("cotl serve: a line of the source is passed over: {over}")
    );
    assert!(
        told[3].ends_with(&format!("failed: limit: the source: {over}")),
        "{told:#?}"
    );
}

/// A line of which nobody knows how many bytes follow it is the last that is read: what stands
/// behind it may be what another person gave, and is not taken for what the source says.
#[test]
fn a_source_that_goes_astray_is_heard_no_more() {
    let scratch = Scratch::new("raw-astray");
    for (line, why) in [
        (r#"printf 'no JSON\n'"#, "no object of JSON"),
        (r#"printf '{"kind": "log", "text": "\377"}\n'"#, "UTF-8"),
        (
            r#"say '{"kind": "event", "name": "cam.frame", "fields": {"image": {"$at": 0}}, "bytes": 7}'"#,
            "no list of lengths",
        ),
    ] {
        let steps = format!(
            r#"say '{{"kind": "hello", "protocol": 0, "pack": "cam", "version": 1, "bytes": true}}'
hear
{line}
say '{{"kind": "event", "event": 1, "name": "cam.frame", "fields": {{"image": "AQI="}}}}'
while IFS= read -r line; do printf '%s\n' "$line" >> "$heard"; done
"#
        );
        let (ended, heard) = spoken(&scratch, &[], CAM_RULES, CAM, &steps);
        assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
        assert_eq!(heard.len(), 1, "{line}: {heard:#?}");
        assert_eq!(out(&ended), "", "{line}");
        let told = err(&ended);
        assert!(
            told.contains(why) && told.lines().count() == 1,
            "{line}: {told}"
        );
        std::fs::remove_file(scratch.path("heard")).expect("what it heard");
    }
}

/// The host says how long a line may be where bytes stand behind lines, since a longer one
/// ends the source: one of just that length is heard, and so is what follows it.
#[test]
fn a_source_hears_how_long_its_lines_may_be() {
    let scratch = Scratch::new("raw-long");
    let place = scratch.file(
        "place.json",
        r#"{"place": "short", "level": 2, "packs": ["clock", "env", "file", "files", "proc", "out", "script"],
            "only": ["out.*"], "units": 10000000, "calls": 10000, "parallel": 64,
            "limits": {"text": 20000, "list": 1000}}"#,
    );
    let event = |id: u32, length: usize| {
        let line = format!(
            r#"{{"kind": "event", "event": {id}, "name": "cam.frame", "fields": {{"said": ""}}}}"#
        );
        let said = format!(r#""said": "{}""#, "a".repeat(length - line.len()));
        format!("say '{}'\n", line.replace(r#""said": """#, &said))
    };
    let steps = [
        r#"say '{"kind": "hello", "protocol": 0, "pack": "cam", "version": 1, "bytes": true}'
hear
"#,
        &event(1, 20_000),
        &event(2, 200),
        "hear; hear\n",
        &event(3, 20_001),
        &event(4, 200),
        "while IFS= read -r line; do printf '%s\\n' \"$line\" >> \"$heard\"; done\n",
    ]
    .concat();
    let rules = "on cam.frame { out.print len(event.said) }\n";
    let (ended, heard) = spoken(&scratch, &["--place", &place], rules, CAM, &steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(
        heard,
        [
            r#"{"kind": "watches", "watches": [{"watch": 1, "name": "cam.frame"}], "bytes": true, "limits": {"text": 20000}}"#,
            r#"{"kind": "answer", "event": 1}"#,
            r#"{"kind": "answer", "event": 2}"#,
        ]
    );
    assert_eq!(out(&ended).lines().count(), 2, "{}", out(&ended));
    let told = err(&ended);
    assert!(
        told.contains("longer than") && told.lines().count() == 1,
        "{told}"
    );
}

/// Bytes that were cut off are none: the line before them is passed over as the output ends.
#[test]
fn bytes_that_were_cut_off_lose_their_line() {
    let scratch = Scratch::new("raw-cut");
    let steps = r#"say '{"kind": "hello", "protocol": 0, "pack": "cam", "version": 1, "bytes": true}'
hear
say '{"kind": "event", "event": 1, "name": "cam.frame", "fields": {"image": {"$at": 0}}, "bytes": [3]}'
printf ab
rest
"#;
    let (ended, heard) = spoken(&scratch, &[], CAM_RULES, CAM, steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!((heard.len(), out(&ended).as_str()), (1, ""), "{heard:#?}");
    assert_eq!(
        err(&ended),
        "cotl serve: the output of the source ended before the bytes of its last line had come: the line is passed over\n"
    );
}

/// A host that works its runs out reads bytes as any other, and prints its answer as JSON.
#[test]
fn a_dry_run_reads_bytes_and_prints_their_text() {
    let scratch = Scratch::new("raw-dry");
    let steps = r#"say '{"kind": "hello", "protocol": 0, "pack": "cam", "version": 1, "bytes": true}'
hear
say '{"kind": "event", "event": 1, "name": "cam.frame", "fields": {"image": {"$at": 0}}, "bytes": [2]}'
printf '\001\002'
rest
"#;
    let rules = "on cam.frame { return keep(event.image) }\n";
    let (ended, heard) = spoken(&scratch, &["--dry-run"], rules, CAM, steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    // The source is answered with nothing, as of any host that works its runs out.
    assert_eq!(heard[1..], [r#"{"kind": "answer", "event": 1}"#]);
    assert!(
        out(&ended).contains(
            "{\"kind\": \"answer\", \"event\": 1, \"answer\": \"keep\", \"with\": {\"thumb\": \"AQI=\"}}\n"
        ),
        "{}",
        out(&ended)
    );
}

/// A pack with streams: one of lists of texts, one of bytes, and one of the numbers from 1 on.
/// Its other fact is none, so no rule reads it.
const ROWS: &str = r#"{
  "pack": "db",
  "version": 1,
  "facts": [
    {"name": "db.rows", "stream": true, "type": {"type": "array", "items": {"type": "string"}},
     "params": {"type": "object", "properties": {"of": {"type": "string"}, "from": {"type": "integer"}}, "required": ["of"]}},
    {"name": "db.parts", "stream": true, "type": {"type": "string", "contentEncoding": "base64"},
     "params": {"type": "object", "properties": {"key": {"type": "string", "contentEncoding": "base64"}}, "required": ["key"]}},
    {"name": "db.size", "type": {"type": "integer"}}
  ],
  "actions": [{"name": "db.note", "main": "text",
    "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}],
  "events": [{"name": "job", "fields": {"type": "object", "properties": {"n": {"type": "integer"}}}}]
}"#;

const ROWS_HELLO: &str =
    "say '{\"kind\": \"hello\", \"protocol\": 0, \"pack\": \"db\", \"version\": 1}'\nhear\n";

/// The event that sets a rule of the pack off, with its number.
fn job(n: u32) -> String {
    format!("say '{{\"kind\": \"event\", \"name\": \"job\", \"fields\": {{\"n\": {n}}}}}'\n")
}

/// A rule goes through a stream of the source: it is opened with its arguments, one element is
/// asked for after the other, and nothing is said of a stream that ended by itself. One that is
/// left early, by the loop, by the end of the run or by its failure, is closed.
#[test]
fn a_rule_goes_through_a_stream_of_the_source() {
    let scratch = Scratch::new("rows");
    let rules = r#"on job when event.n == 1 {
  for row in db.rows("all", from=2) { out.print join(row, "+") }
  out.print "over"
}

on job when event.n == 2 {
  for row in db.rows("first") take 1 { out.print row[0] }
  for _row in db.rows("left") { stop }
}

on job when event.n == 3 {
  for _row in db.rows("failed") { fail "no more" }
}
"#;
    let steps = format!(
        r#"{ROWS_HELLO}{}hear; hear
say '{{"kind": "element", "stream": 1, "gives": ["a", "b"]}}'
hear
say '{{"kind": "element", "stream": 1, "gives": []}}'
hear
say '{{"kind": "no_more", "stream": 1}}'
{}hear; hear
say '{{"kind": "element", "stream": 2, "gives": ["c"]}}'
hear; hear; hear
say '{{"kind": "element", "stream": 3, "gives": ["d"]}}'
hear
{}hear; hear
say '{{"kind": "element", "stream": 4, "gives": ["e"]}}'
hear
rest
"#,
        job(1),
        job(2),
        job(3)
    );
    let file = scratch.path("made.jsonl");
    let (ended, heard) = spoken(&scratch, &["--record", &file], rules, ROWS, &steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(
        heard[1..],
        [
            r#"{"kind": "open", "stream": 1, "fact": "db.rows", "with": {"of": "all", "from": 2}}"#,
            r#"{"kind": "next", "stream": 1}"#,
            r#"{"kind": "next", "stream": 1}"#,
            r#"{"kind": "next", "stream": 1}"#,
            r#"{"kind": "open", "stream": 2, "fact": "db.rows", "with": {"of": "first"}}"#,
            r#"{"kind": "next", "stream": 2}"#,
            r#"{"kind": "close", "stream": 2}"#,
            r#"{"kind": "open", "stream": 3, "fact": "db.rows", "with": {"of": "left"}}"#,
            r#"{"kind": "next", "stream": 3}"#,
            r#"{"kind": "close", "stream": 3}"#,
            r#"{"kind": "open", "stream": 4, "fact": "db.rows", "with": {"of": "failed"}}"#,
            r#"{"kind": "next", "stream": 4}"#,
            r#"{"kind": "close", "stream": 4}"#,
        ]
    );
    let printed = "a+b\n\nover\nc\n";
    assert_eq!(out(&ended), printed);
    let told = err(&ended);
    assert!(
        told.contains("rules.cotl:12: failed: failed: no more"),
        "{told}"
    );
    assert_eq!(told.lines().count(), 1, "{told}");

    // What the host wrote down has the elements, and is played without the source.
    let (rules, pack) = (scratch.path("rules.cotl"), scratch.path("pack.json"));
    let played = cotl()
        .args([
            "try", "--place", "serve", "--pack", &pack, "--events", &file, &rules,
        ])
        .ended();
    // One of the runs fails, here as there.
    assert_eq!(played.status.code(), Some(1), "{}", out(&played));
    for line in [
        "\"a+b\"",
        "\"over\"",
        "\"c\"",
        "rules.cotl:12: failed: no more",
    ] {
        assert!(out(&played).contains(line), "{line}: {}", out(&played));
    }
}

#[test]
fn the_transcript_of_a_stream_of_the_source_is_played() {
    let scratch = Scratch::new("rows-transcript");
    let pack = r#"{
  "pack": "http",
  "version": 1,
  "facts": [{"name": "http.rows", "stream": true, "type": {"type": "array"},
    "params": {"type": "object", "properties": {"of": {"type": "string"}}, "required": ["of"]}}],
  "events": [{"name": "http.post", "fields": {"type": "object", "properties": {"body": {"type": "string"}}}}]
}"#;
    let rules =
        "on http.post {\n  for row in http.rows(event.body) { out.print join(row, \" \") }\n}\n";
    let lines = transcript("\"kind\": \"open\"");
    assert_eq!(lines.len(), 6);
    let steps = format!(
        "say '{{\"kind\": \"hello\", \"protocol\": 0, \"pack\": \"http\", \"version\": 1}}'\nhear\n{}rest\n",
        played(&lines)
    );
    let (ended, heard) = spoken(&scratch, &[], rules, pack, &steps);
    assert_eq!((&*out(&ended), &*err(&ended)), ("a b\n", ""));
    assert_eq!(heard[1..], of_host(&lines));
}

/// How a stream of the source fails. The source is told of it where the stream goes on there.
#[test]
fn a_stream_of_the_source_fails_its_for() {
    let rules = r#"action all() {
  for row in db.rows("x") { out.print row[0] }
}

on job {
  all else { out.print f"{failed.code}: {failed.message}" }
}
"#;
    for (name, says, told, closed) in [
        (
            "midway",
            r#"say '{"kind": "element", "stream": 1, "gives": ["a"]}'; hear
say '{"kind": "no_more", "stream": 1, "code": "busy", "message": "the table is locked"}'"#,
            "a\nbusy: the table is locked\n",
            false,
        ),
        (
            "kind",
            r#"say '{"kind": "element", "stream": 1, "gives": ["a", 7]}'; hear"#,
            "bad_input: an element of what `db.rows` gives takes a text, and this is an int\n",
            true,
        ),
        (
            "gone",
            "",
            "refused: the output of the source ended before it gave the next element\n",
            false,
        ),
    ] {
        let scratch = Scratch::new(&format!("rows-{name}"));
        let steps = format!("{ROWS_HELLO}{}hear; hear\n{says}\nrest\n", job(1));
        let (ended, heard) = spoken(&scratch, &[], rules, ROWS, &steps);
        assert_eq!(out(&ended), told, "{name}: {}", err(&ended));
        assert_eq!(err(&ended), "", "{name}");
        let last = heard.last().map(String::as_str);
        let is_closed = last == Some(r#"{"kind": "close", "stream": 1}"#);
        assert_eq!(is_closed, closed, "{name}: {heard:#?}");
    }
}

/// A run that is ended closes its streams, and what was on its way to it is passed over
/// without a word. What no run asked for is told.
#[test]
fn what_comes_for_a_stream_that_is_closed_is_passed_over() {
    let scratch = Scratch::new("rows-crossed");
    let rules = r#"on job mode restart {
  defer { out.print f"{event.n} ends" }
  for row in db.rows(f"{event.n}") { out.print row[0] }
}
"#;
    // The second event ends the first run, which waits for an element: that comes too late.
    let steps = format!(
        r#"{ROWS_HELLO}{}hear; hear
{}hear; hear; hear
say '{{"kind": "element", "stream": 1, "gives": ["late"]}}'
say '{{"kind": "no_more", "stream": 1}}'
say '{{"kind": "element", "stream": 2, "gives": ["asked"]}}'
hear
say '{{"kind": "no_more", "stream": 2}}'
say '{{"kind": "element", "stream": 3, "gives": ["never"]}}'
say '{{"kind": "no_more", "stream": 0}}'
rest
"#,
        job(1),
        job(2)
    );
    let (ended, heard) = spoken(&scratch, &[], rules, ROWS, &steps);
    assert_eq!(out(&ended), "1 ends\nasked\n2 ends\n", "{}", err(&ended));
    assert_eq!(
        err(&ended),
        "cotl serve: a line of the source is passed over: it says something of a stream that the host did not open\n"
    );
    assert_eq!(heard[3], r#"{"kind": "close", "stream": 1}"#, "{heard:#?}");
}

/// A source that says more than it was asked for: an element is passed over and told, and the
/// end of the stream is taken where the next element is asked for.
#[test]
fn a_source_that_is_ahead_of_the_host_gives_no_element_more() {
    let scratch = Scratch::new("rows-ahead");
    let rules = r#"on job {
  for row in db.rows("x") {
    db.note row[0]
    out.print row[0]
  }
  out.print "over"
}
"#;
    let steps = format!(
        r#"{ROWS_HELLO}{}hear; hear
say '{{"kind": "element", "stream": 1, "gives": ["one"]}}'
hear
say '{{"kind": "element", "stream": 1, "gives": ["two"]}}'
say '{{"kind": "no_more", "stream": 1}}'
say '{{"kind": "done", "call": 1}}'
rest
"#,
        job(1)
    );
    let (ended, heard) = spoken(&scratch, &[], rules, ROWS, &steps);
    assert_eq!(out(&ended), "one\nover\n");
    assert_eq!(
        err(&ended),
        "cotl serve: a line of the source is passed over: it gives an element of a stream, and the host has asked for none\n"
    );
    assert!(
        heard
            .last()
            .is_some_and(|last| last.contains("\"do\": \"db.note\"")),
        "{heard:#?}"
    );
}

/// An element that is more than a value of the place may be, and one in a line that is lost,
/// fail the stream that they are of, which is closed then; a line of which nobody can say what
/// it is about fails each that is waited for.
#[test]
fn an_element_that_passes_a_limit_fails_its_stream() {
    let scratch = Scratch::new("rows-limit");
    let rules = r#"on job mode parallel 4 {
  defer { out.print f"{event.n} is over" }
  for row in db.rows(f"{event.n}") { out.print len(row) }
}
"#;
    let place = scratch.file(
        "place.json",
        r#"{"place": "short", "level": 2, "packs": ["out"],
            "units": 10000000, "calls": 10000,
            "limits": {"text": 20000, "list": 1000}}"#,
    );
    let steps = format!(
        r#"{ROWS_HELLO}{}hear; hear
list=$(n=0; while [ $n -lt 1200 ]; do printf '"",'; n=$((n + 1)); done; printf '""')
say "{{\"kind\": \"element\", \"stream\": 1, \"gives\": [$list]}}"
hear
{}hear; hear
pad=$(printf '%021000d' 0)
say "{{\"kind\": \"element\", \"stream\": 2, \"gives\": [\"$pad\"]}}"
hear
{}hear; hear
{}hear; hear
say "{{\"gives\": [\"$pad\"], \"stream\": 3, \"kind\": \"element\"}}"
hear; hear
rest
"#,
        job(1),
        job(2),
        job(3),
        job(4)
    );
    let (ended, heard) = spoken(&scratch, &["--place", &place], rules, ROWS, &steps);
    let printed = out(&ended);
    let mut lines: Vec<&str> = printed.lines().collect();
    lines.sort_unstable();
    assert_eq!(
        lines,
        ["1 is over", "2 is over", "3 is over", "4 is over"],
        "{heard:#?}"
    );
    let told = err(&ended);
    let failed = told
        .lines()
        .filter(|line| line.contains("rules.cotl:3: failed: limit: the source: "));
    assert_eq!(failed.count(), 4, "{told}");
    let closes = heard.iter().filter(|line| line.contains("\"close\""));
    assert_eq!(closes.count(), 4, "{heard:#?}");
}

/// The arguments and the elements of a stream have their bytes behind the line, where both
/// sides said that they can, and as their text where not.
#[test]
fn bytes_go_into_a_stream_and_come_from_it_as_they_are() {
    let rules = r#"on job {
  for part in db.parts(x"00ff") { out.print hex.encode(part) }
}
"#;
    for raw in [true, false] {
        let scratch = Scratch::new(&format!("rows-bytes-{raw}"));
        let (hello, takes, element) = match raw {
            true => (
                r#", "bytes": true"#,
                "takes 2\n",
                "say '{\"kind\": \"element\", \"stream\": 1, \"gives\": {\"$at\": 0}, \"bytes\": [3]}'\nprintf '\\n{\\000'",
            ),
            false => (
                "",
                "",
                "say '{\"kind\": \"element\", \"stream\": 1, \"gives\": \"CnsA\"}'",
            ),
        };
        let steps = format!(
            r#"{TAKES}say '{{"kind": "hello", "protocol": 0, "pack": "db", "version": 1{hello}}}'
hear
{}hear
{takes}hear
{element}
hear
say '{{"kind": "no_more", "stream": 1}}'
rest
"#,
            job(1)
        );
        let (ended, heard) = spoken(&scratch, &[], rules, ROWS, &steps);
        assert_eq!((&*out(&ended), &*err(&ended)), ("0a7b00\n", ""), "{raw}");
        let open = match raw {
            true => {
                r#"{"kind": "open", "stream": 1, "fact": "db.parts", "with": {"key": {"$at": 0}}, "bytes": [2]}"#
            }
            false => {
                r#"{"kind": "open", "stream": 1, "fact": "db.parts", "with": {"key": "AP8="}}"#
            }
        };
        assert_eq!(heard[1], open, "{heard:#?}");
        assert_eq!(heard[2] == " 00 ff", raw, "{heard:#?}");
    }
}

/// A host that works its runs out reads the streams of its source, as it reads each fact,
/// unless it is told what to assume for one.
#[test]
fn a_dry_run_goes_through_a_stream_of_the_source() {
    let rules = r#"on job {
  for row in db.rows("x") { out.print row[0] }
}
"#;
    let read = format!(
        r#"{ROWS_HELLO}{}hear; hear
say '{{"kind": "element", "stream": 1, "gives": ["read"]}}'
hear
say '{{"kind": "no_more", "stream": 1}}'
rest
"#,
        job(1)
    );
    let assumed = format!("{ROWS_HELLO}{}rest\n", job(1));
    for (name, options, steps, printed) in [
        ("rows-dry", &["--dry-run"][..], read, "out.print \"read\""),
        (
            "rows-assumed",
            &["--dry-run", "--assume", "db.rows=[[\"given\"]]"][..],
            assumed,
            "out.print \"given\"",
        ),
    ] {
        let scratch = Scratch::new(name);
        let (ended, heard) = spoken(&scratch, options, rules, ROWS, &steps);
        assert!(
            out(&ended).contains(printed),
            "{}{}",
            out(&ended),
            err(&ended)
        );
        assert_eq!(err(&ended), "", "{name}");
        assert_eq!(heard.len(), if name == "rows-dry" { 4 } else { 1 });
    }
}

/// Uses that go through a stream of the source are done within the run, also with `parallel`,
/// since the host has one line to the source: each waits beside the others, and what they give
/// stands in the order of the list.
#[test]
fn uses_with_parallel_go_through_a_stream_of_the_source_within_the_run() {
    let scratch = Scratch::new("rows-turns");
    let rules = r#"action first(of: text) {
  for row in db.rows(of) take 1 { return row[0] }
}

on job {
  first of each of in ["a", "b", "c"] parallel 2 as rows
  out.print join(rows, " ")
}
"#;
    let steps = format!(
        r#"{ROWS_HELLO}{}hear; hear; hear; hear
say '{{"kind": "element", "stream": 2, "gives": ["two"]}}'
hear; hear; hear
say '{{"kind": "element", "stream": 1, "gives": ["one"]}}'
hear
say '{{"kind": "element", "stream": 3, "gives": ["three"]}}'
hear
rest
"#,
        job(1)
    );
    let (ended, heard) = spoken(&scratch, &[], rules, ROWS, &steps);
    assert_eq!((&*out(&ended), &*err(&ended)), ("one two three\n", ""));
    let said: Vec<String> = heard[1..]
        .iter()
        .map(|line| {
            let stream = line.split("\"stream\": ").nth(1).unwrap_or_default();
            format!(
                "{} {}",
                line.split('"').nth(3).unwrap_or_default(),
                &stream[..1]
            )
        })
        .collect();
    assert_eq!(
        said,
        [
            "open 1", "next 1", "open 2", "next 2", "close 2", "open 3", "next 3", "close 1",
            "close 3"
        ],
        "{heard:#?}"
    );
}

/// Of the facts of a source only its streams are there, and a place of its own says so.
#[test]
fn a_fact_of_the_source_that_is_no_stream_is_not_there() {
    let scratch = Scratch::new("rows-fact");
    let rules = "on job when db.size > 1 { out.print \"more\" }\n";
    let (ended, heard) = spoken(&scratch, &[], rules, ROWS, "");
    assert_eq!(ended.status.code(), Some(2));
    let told = err(&ended);
    assert!(
        told.contains("the place `serve` does not mount `db.size`")
            && told.contains("of its facts a source gives streams alone"),
        "{told}"
    );
    assert!(heard.is_empty());
}

/// A source that closes its input is asked for nothing more: what it was not told fails, and
/// what it was told is waited for.
#[test]
fn a_stream_of_a_source_that_reads_no_more_fails() {
    let scratch = Scratch::new("rows-deaf");
    let rules = r#"action all() {
  for row in db.rows("x") { out.print row[0] }
}

on job {
  all else { out.print f"{failed.code}: {failed.message}" }
  all else { out.print f"{failed.code}: {failed.message}" }
}
"#;
    let steps = format!(
        r#"{ROWS_HELLO}{}hear; hear
exec <&-
say '{{"kind": "element", "stream": 1, "gives": ["one"]}}'
sleep 1
"#,
        job(1)
    );
    let (ended, _) = spoken(&scratch, &[], rules, ROWS, &steps);
    let printed = out(&ended);
    let lines: Vec<&str> = printed.lines().collect();
    assert_eq!(lines.len(), 3, "{printed}{}", err(&ended));
    assert_eq!(lines[0], "one");
    for line in &lines[1..] {
        assert!(
            line.starts_with("refused: the source ") && line.contains("its input"),
            "{line}"
        );
    }
}

/// Once the output of the source has ended it gives nothing more, though it may still read: one
/// that was waited for fails, and neither is the next element of another asked for nor is a
/// stream opened.
#[test]
fn a_source_whose_output_has_ended_is_asked_for_no_element() {
    let scratch = Scratch::new("rows-over");
    let rules = r#"action inner() {
  for row in db.rows("b") { out.print row[0] }
}

action outer() {
  for row in db.rows("a") {
    out.print row[0]
    inner else { out.print f"{failed.code}: {failed.message}" }
  }
}

on job {
  outer else { out.print f"{failed.code}: {failed.message}" }
  outer else { out.print f"{failed.code}: {failed.message}" }
}
"#;
    let steps = format!(
        r#"{ROWS_HELLO}{}hear; hear
say '{{"kind": "element", "stream": 1, "gives": ["one"]}}'
hear; hear
exec >&-
rest
"#,
        job(1)
    );
    let (ended, heard) = spoken(&scratch, &[], rules, ROWS, &steps);
    assert_eq!(
        out(&ended),
        "one\n\
         refused: the output of the source ended before it gave the next element\n\
         refused: the output of the source has ended: it can give no element of `db.rows`\n\
         refused: the output of the source has ended: it can give no element of `db.rows`\n",
        "{}",
        err(&ended)
    );
    assert_eq!(heard.len(), 5, "{heard:#?}");
    assert_eq!(heard[4], r#"{"kind": "next", "stream": 2}"#);
}

/// A source that reads nothing is asked for elements until the host closes its input. What the
/// pipe had not taken by then never comes to it, so nobody waits for an element of that.
#[test]
fn a_stream_of_which_the_source_was_not_asked_fails() {
    let scratch = Scratch::new("rows-unread");
    let rules = r#"action all(of) {
  for row in db.rows(of) { out.print row[0] }
}

on job mode parallel 400 when event.n >= 0 {
  all event.pad else {
    out.print f"{event.n}: {failed.code}: {failed.message}"
    stop
  }
  out.print f"{event.n}: done"
}

on job when event.n < 0 {
  all "the last" else { file.write event.path text="over" }
}
"#;
    let place = scratch.file(
        "place.json",
        r#"{"place": "short", "level": 2, "packs": ["clock", "env", "file", "files", "proc", "out", "script"],
            "only": ["out.*", "file.write"], "units": 10000000, "calls": 10000, "parallel": 64,
            "limits": {"text": 20000, "list": 1000}}"#,
    );
    let pack = ROWS.replace(
        r#""n": {"type": "integer"}"#,
        r#""n": {"type": "integer"}, "pad": {"type": "string"}, "path": {"type": "string"}"#,
    );
    let over = scratch.path("over");
    assert!(!over.contains(['\'', '"', '\\']), "{over}");
    let steps = format!(
        r#"{ROWS_HELLO}pad=$(printf '%01000d' 0)
n=0
while [ $n -lt 300 ]; do
  say "{{\"kind\": \"event\", \"name\": \"job\", \"fields\": {{\"n\": $n, \"pad\": \"$pad\"}}}}"
  n=$((n + 1))
done
say '{{"kind": "event", "name": "job", "fields": {{"n": -1, "path": "{over}"}}}}'
while [ ! -e '{over}' ]; do sleep 0.05; done
while IFS= read -r line; do
  case "$line" in
    *'"kind": "next"'*)
      stream=${{line#*\"stream\": }}
      say "{{\"kind\": \"no_more\", \"stream\": ${{stream%\}}}}}}"
      ;;
  esac
done
"#
    );
    let (ended, _) = spoken(&scratch, &["--place", &place], rules, &pack, &steps);
    assert_eq!(ended.status.code(), Some(0), "{}", err(&ended));
    assert_eq!(
        err(&ended),
        "cotl serve: the source does not read what the host says: its input is closed\n"
    );
    let printed = out(&ended);
    let mut ended_as = [0usize; 3];
    let mut numbers: Vec<usize> = Vec::new();
    for line in printed.lines() {
        let (number, how) = line
            .split_once(": ")
            .expect("a number and how the run ended");
        numbers.push(number.parse().expect("the number of an event"));
        let which = match how {
            "done" => 0,
            "refused: the source can be asked for no element of `db.rows`: it reads its input no more" => {
                1
            }
            "refused: the source was not asked for the next element: its input was closed before it took the line" => {
                2
            }
            other => panic!("{other}"),
        };
        ended_as[which] += 1;
    }
    numbers.sort_unstable();
    assert_eq!(numbers, (0..300).collect::<Vec<usize>>());
    assert!(ended_as.iter().all(|runs| *runs > 0), "{ended_as:?}");
}

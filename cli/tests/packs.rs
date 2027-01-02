//! `cotl run` with the packs of programs (RFC 0018, "Packs from a program"): when
//! the program of a pack starts, what is said to it and what it says, what becomes
//! of a use where it does wrong, how it is ended, and which packs go with which place.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

mod common;

use common::{Starts, own_time, running, running_as};

const RFC_0018: &str =
    include_str!("../../docs/en/rfcs/0018-cotl-run-a-host-for-everyday-scripts.md");

/// A folder of one test, which is removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let folder = common::temp_dir().join(format!("cotl-packs-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("the folder is made");
        // The host says whole paths, where no link is left.
        Self(folder.canonicalize().expect("a whole path"))
    }

    fn path(&self, name: &str) -> String {
        let path = self.0.join(name);
        path.to_str().expect("a path of UTF-8").to_owned()
    }

    fn file(&self, name: &str, text: &str) -> String {
        let path = self.path(name);
        if let Some(folder) = Path::new(&path).parent() {
            std::fs::create_dir_all(folder).expect("the folder is made");
        }
        std::fs::write(&path, text).expect("the file is written");
        path
    }

    /// A file that can be started. Another program writes it: while this one had it
    /// open, a test beside this one might start a program, which has the open file
    /// for a moment, and the system starts no file that is open for writing.
    fn program(&self, name: &str, text: &str) {
        let path = self.path(name);
        let written = Command::new("sh")
            .args(["-c", "printf %s \"$2\" > \"$1\" && chmod +x \"$1\"", "sh"])
            .args([path.as_str(), text])
            .ended();
        assert!(written.status.success(), "{written:?}");
    }

    /// What the program of the pack heard and wrote down.
    fn heard(&self) -> String {
        std::fs::read_to_string(self.0.join("heard")).unwrap_or_default()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What a program of `sh` begins with. It says a line; it hears a line of the host
/// and writes it into the file of its first word; and for the rest it hears until
/// its input ends, and writes that down as well.
const PROGRAM: &str = r#"heard="$1"
printf 'started\n' >> "$heard"
say() { printf '%s\n' "$1"; }
hear() { IFS= read -r line || exit 3; printf '%s\n' "$line" >> "$heard"; }
rest() { while IFS= read -r line; do printf '%s\n' "$line" >> "$heard"; done; printf 'ended\n' >> "$heard"; }
hello() { say '{"kind": "hello", "protocol": 0, "pack": "db", "version": 1}'; }
"#;

/// The pack `db` with a shell for its program, which does the steps.
fn db(steps: &str) -> String {
    pack(
        "db",
        &["sh", "-c", &format!("{PROGRAM}{steps}"), "sh", "./heard"],
    )
}

/// A pack with one action that reads, one that writes, an event and a fact, whose
/// program is this command.
fn pack(name: &str, program: &[&str]) -> String {
    // The texts are of ASCII, which Rust writes between quotes as JSON does.
    format!(
        r#"{{"pack": "{name}", "version": 1, "program": {program:?},
 "actions": [
  {{"name": "{name}.query", "main": "sql", "effect": ["reads"],
    "params": {{"type": "object", "required": ["sql"], "properties": {{"sql": {{"type": "string"}}}}}}}},
  {{"name": "{name}.close", "effect": ["writes"]}}
 ],
 "events": [{{"name": "{name}.changed"}}],
 "facts": [{{"name": "{name}.size", "gives": {{"type": "integer"}}}}]}}"#
    )
}

/// The command of the tool with its words, in the folder of the test. It has no
/// environment but the path on which a program is found.
fn tool(scratch: &Scratch, words: &[&str]) -> Command {
    let mut command = common::command(env!("CARGO_BIN_EXE_cotl"));
    command
        .args(words)
        .current_dir(&scratch.0)
        .env_clear()
        .env("PATH", "/usr/bin:/bin");
    command
}

fn cotl(scratch: &Scratch, words: &[&str]) -> Output {
    tool(scratch, words).ended()
}

fn out(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn err(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// A script in the place `run` with the pack of `db.json` that does the steps.
fn script(steps: &str) -> String {
    format!("place run pack \"db.json\"\n\naction main() {{\n{steps}}}\n")
}

/// The block of the section on these packs that is fenced so.
fn block(fence: &str) -> &'static str {
    let section = RFC_0018.split("#### Packs from a program\n").nth(1);
    let block = section.and_then(|section| section.split(&format!("```{fence}\n")).nth(1));
    let block = block.and_then(|rest| rest.split("```\n").next());
    block.expect("the block of the page")
}

/// A time comes as a text, and is one in the script where the pack says so.
#[test]
fn a_time_that_the_program_gives_is_a_time_in_the_script() {
    let scratch = Scratch::new("times");
    let steps = r#"hello; hear; hear
say '{"kind": "done", "call": 1, "gives": {"at": "2026-12-27T09:05:00Z", "of": "2026-12-27T09:05:00Z"}}'
rest"#;
    let times = r#""effect": ["reads"], "gives": {"type": "object", "properties": {"at": {"type": "string", "format": "date-time"}}}"#;
    scratch.file(
        "db.json",
        &db(steps).replacen(r#""effect": ["reads"]"#, times, 1),
    );
    scratch.file(
        "s.cotl",
        &script("  db.query \"last\" as last\n  out.print f\"{last.at.hour} {last.at + 1m} {last.of}\"\n"),
    );
    let ran = cotl(&scratch, &["run", "s.cotl"]);
    assert_eq!(err(&ran), "");
    assert_eq!(out(&ran), "9 2026-12-27T09:06:00Z 2026-12-27T09:05:00Z\n");
}

/// The names of bytes came to packs of this host after 0.1.0, and were anybody's before: a
/// pack that has one is asked for it, and its use is recorded and played again as any other.
#[test]
fn a_name_that_came_later_is_asked_of_the_pack_that_has_it() {
    let scratch = Scratch::new("later-names");
    let program = r#"hello; hear; hear
say '{"kind": "done", "call": 1, "gives": "theirs"}'
hear
say '{"kind": "done", "call": 2, "gives": "as well"}'
rest"#;
    let pack = db(program)
        .replace("db.query", "proc.bytes")
        .replace("db.close", "out.write")
        .replace("db.size", "file.bytes");
    scratch.file("db.json", &pack);
    let steps = "  proc.bytes \"true\" as one\n  out.write as two\n  out.print f\"{one}, {two}\"\n";
    scratch.file("s.cotl", &script(steps));
    let ran = cotl(&scratch, &["run", "--record", "r", "s.cotl"]);
    assert_eq!(err(&ran), "");
    assert_eq!(out(&ran), "theirs, as well\n");
    let heard = scratch.heard();
    for name in ["proc.bytes", "out.write"] {
        assert!(heard.contains(&format!(r#""do": "{name}""#)), "{heard}");
    }
    // Theirs is a fact, which a script does not take, and ours is not there in its place.
    scratch.file(
        "f.cotl",
        &script("  out.print len(file.bytes(\"s.cotl\"))\n"),
    );
    let checked = out(&cotl(&scratch, &["check", "f.cotl"]));
    assert!(checked.contains("does not mount `file.bytes`"), "{checked}");
    let replayed = cotl(&scratch, &["run", "--replay", "r", "s.cotl"]);
    assert_eq!(err(&replayed), "");
    assert_eq!(out(&replayed), "theirs, as well\n");
    assert_eq!(scratch.heard(), heard, "a replay starts no program");
    // It is held to the use, which prints nothing here.
    scratch.file(
        "s.cotl",
        &script("  proc.bytes \"true\" as one\n  out.print one\n"),
    );
    let changed = cotl(&scratch, &["run", "--replay", "r", "s.cotl"]);
    assert!(err(&changed).contains("out.write"), "{}", err(&changed));
}

/// Bytes are a text in base64 to the program, both ways, and bytes in the script.
#[test]
fn bytes_go_to_the_program_and_come_back() {
    let scratch = Scratch::new("bytes-both-ways");
    let bytes = r#"{"type": "string", "contentEncoding": "base64"}"#;
    let pack = |steps: &str| {
        db(steps)
            .replacen(
                r#""effect": ["reads"]"#,
                &format!(r#""effect": ["reads"], "gives": {bytes}"#),
                1,
            )
            .replacen(
                r#""properties": {"#,
                &format!(r#""properties": {{"key": {bytes}, "#),
                1,
            )
    };
    let steps = "  db.query \"q\" key=x\"00 ff\" as got\n  out.print hex.encode(got)\n";
    scratch.file("s.cotl", &script(steps));
    let answer = |gives: &str| {
        format!(
            "hello; hear; hear\nsay '{{\"kind\": \"done\", \"call\": 1, \"gives\": {gives}}}'\nrest"
        )
    };
    scratch.file("db.json", &pack(&answer("\"iVBORw==\"")));
    let ran = cotl(&scratch, &["run", "s.cotl"]);
    assert_eq!(err(&ran), "");
    assert_eq!(out(&ran), "89504e47\n");
    assert!(
        scratch.heard().contains(r#""key": "AP8=""#),
        "{}",
        scratch.heard()
    );

    scratch.file("db.json", &pack(&answer("\"iVBORw\"")));
    let ran = cotl(&scratch, &["run", "s.cotl"]);
    assert_eq!((out(&ran).as_str(), ran.status.code()), ("", Some(1)));
    assert!(
        err(&ran).contains("bad_input: what came is a text that is no base64"),
        "{}",
        err(&ran)
    );

    // A program could not tell the two apart where one place takes both.
    let both = db("rest").replacen(
        r#""properties": {"#,
        &format!(r#""properties": {{"key": {{"anyOf": [{{"type": "string"}}, {bytes}]}}, "#),
        1,
    );
    scratch.file("db.json", &both);
    for words in [&["run", "s.cotl"][..], &["check", "--pack", "db.json"]] {
        let ran = cotl(&scratch, words);
        assert_ne!(ran.status.code(), Some(0), "{words:?}");
        let why = "actions[0].params.properties.key: it takes both a text and bytes";
        assert!(
            err(&ran).contains(why) || out(&ran).contains(why),
            "{words:?}: {}{}",
            out(&ran),
            err(&ran)
        );
    }
}

#[test]
fn the_example_of_the_page_runs_from_every_folder() {
    let scratch = Scratch::new("page");
    scratch.file("shop/db.json", block("json"));
    scratch.file("shop/orders.cotl", block("text"));
    scratch.program(
        "shop/db-pack",
        "#!/bin/sh\n\
         echo '{\"kind\": \"hello\", \"protocol\": 0, \"pack\": \"db\", \"version\": 1}'\n\
         while read -r line; do\n\
         printf '%s\\n' \"$line\" >> heard\n\
         case $line in *call*) echo '{\"kind\": \"done\", \"call\": 1, \"gives\": [{\"id\": 7, \"total\": 12.5}, {\"id\": 9, \"total\": 3}]}';; esac\n\
         done\n",
    );
    // The program has the working folder of the script, where it writes down what
    // it hears, and is found beside the file of its pack.
    let ran = cotl(&scratch, &["run", "shop/orders.cotl", "ada"]);
    assert_eq!(out(&ran), "7: 12.5\n9: 3\n", "{}", err(&ran));
    assert_eq!(err(&ran), "");
    assert_eq!(ran.status.code(), Some(0));
    assert_eq!(
        scratch.heard(),
        "{\"kind\": \"watches\", \"watches\": []}\n\
         {\"kind\": \"call\", \"call\": 1, \"do\": \"db.query\", \"with\": {\"sql\": \"select id, total from orders where customer = ?\", \"values\": [\"ada\"]}}\n"
    );
    // A link to the script leads to its folder, and a link to the pack to that of
    // the pack: both are found from there.
    std::fs::create_dir(scratch.0.join("bin")).expect("a folder");
    let link = scratch.0.join("bin/orders");
    std::os::unix::fs::symlink("../shop/orders.cotl", &link).expect("a link");
    let ran = cotl(&scratch, &["run", "bin/orders", "ada"]);
    assert_eq!(out(&ran), "7: 12.5\n9: 3\n", "{}", err(&ran));
    let link = scratch.0.join("bin/linked.json");
    std::os::unix::fs::symlink("../shop/db.json", &link).expect("a link");
    let words = [
        "run",
        "--pack",
        "bin/linked.json",
        "shop/orders.cotl",
        "ada",
    ];
    let ran = cotl(&scratch, &words);
    assert_eq!(out(&ran), "7: 12.5\n9: 3\n", "{}", err(&ran));
}

#[test]
fn a_program_starts_with_the_first_use_and_once() {
    let scratch = Scratch::new("once");
    scratch.file(
        "db.json",
        &db("hello; hear; hear; say '{\"kind\": \"done\", \"call\": 1, \"gives\": \"one\"}'\n\
             hear; say '{\"kind\": \"done\", \"call\": 2}'\n\
             hear; say '{\"kind\": \"failed\", \"call\": 3, \"code\": \"db_locked\", \"message\": \"it is locked\"}'\n\
             rest\n"),
    );
    scratch.file(
        "a.cotl",
        "place run pack \"db.json\"\n\naction main(uses: bool = false) {\n  \
         out.print file.exists(\"heard\")\n  \
         if not uses { return none }\n  \
         defer {\n    db.close else { out.print f\"closing: {failed.code}\" }\n  }\n  \
         db.query \"1\" as one\n  db.query \"2\" as two\n  out.print f\"{one} {json.text(two)}\"\n}\n",
    );
    // No use, no program.
    let ran = cotl(&scratch, &["run", "a.cotl"]);
    assert_eq!((out(&ran).as_str(), err(&ran).as_str()), ("false\n", ""));
    assert_eq!(scratch.heard(), "");
    // Each command that does nothing starts none.
    for words in [
        vec!["check", "a.cotl"],
        vec!["effects", "a.cotl"],
        vec!["describe", "a.cotl"],
        vec![
            "try",
            "a.cotl:3",
            "--assume",
            "uses=true",
            "--assume",
            "db.query=1",
        ],
        vec![
            "run",
            "--dry-run",
            "--assume",
            "db.query=1",
            "a.cotl",
            "--uses",
        ],
        vec!["run", "a.cotl", "--help"],
    ] {
        let done = cotl(&scratch, &words);
        assert_eq!(
            done.status.code(),
            Some(0),
            "{words:?}: {}{}",
            out(&done),
            err(&done)
        );
        assert_eq!(scratch.heard(), "", "{words:?}");
    }
    // The program is there for the last deferred step, and then its input ends.
    let ran = cotl(&scratch, &["run", "a.cotl", "--uses"]);
    assert_eq!(
        out(&ran),
        "false\none null\nclosing: db_locked\n",
        "{}",
        err(&ran)
    );
    assert_eq!((ran.status.code(), err(&ran).as_str()), (Some(0), ""));
    assert_eq!(
        scratch.heard(),
        "started\n\
         {\"kind\": \"watches\", \"watches\": []}\n\
         {\"kind\": \"call\", \"call\": 1, \"do\": \"db.query\", \"with\": {\"sql\": \"1\"}}\n\
         {\"kind\": \"call\", \"call\": 2, \"do\": \"db.query\", \"with\": {\"sql\": \"2\"}}\n\
         {\"kind\": \"call\", \"call\": 3, \"do\": \"db.close\", \"with\": {}}\n\
         ended\n"
    );
}

#[test]
fn uses_side_by_side_are_answered_in_any_order() {
    let scratch = Scratch::new("beside");
    // Three calls are heard before one is answered, and the last is answered first.
    scratch.file(
        "db.json",
        &db("hello; hear; hear; hear; hear\n\
             for n in 3 1 2; do say \"{\\\"kind\\\": \\\"done\\\", \\\"call\\\": $n, \\\"gives\\\": $n}\"; done\n\
             rest\n"),
    );
    scratch.file(
        "a.cotl",
        &script(
            "  db.query it each it in [\"a\", \"b\", \"c\"] concurrent 3 as all\n  out.print json.text(all)\n",
        ),
    );
    let ran = cotl(&scratch, &["run", "a.cotl"]);
    assert_eq!(out(&ran), "[1, 2, 3]\n", "{}", err(&ran));
}

#[test]
fn a_call_with_parallel_reaches_no_program_and_the_workers_read_the_file() {
    let scratch = Scratch::new("parallel");
    scratch.file(
        "db.json",
        &db("hello; hear; hear; say '{\"kind\": \"done\", \"call\": 1, \"gives\": 5}'; rest\n"),
    );
    scratch.file(
        "wrong.cotl",
        "place run pack \"db.json\"\n\naction _one(n) {\n  db.query n\n}\n\naction main() {\n  _one it each it in [\"1\", \"2\"] parallel 2\n}\n",
    );
    let checked = cotl(&scratch, &["check", "wrong.cotl"]);
    assert_eq!(checked.status.code(), Some(1));
    assert!(out(&checked).contains("db.query"), "{}", out(&checked));
    let ran = cotl(&scratch, &["run", "wrong.cotl"]);
    assert_eq!((ran.status.code(), scratch.heard().as_str()), (Some(2), ""));
    // A use apart loads the file, whose other action uses the pack.
    scratch.file(
        "a.cotl",
        "place run pack \"db.json\"\n\naction _twice(n: int) {\n  return n * 2\n}\n\naction main() {\n  db.query \"1\" as five\n  _twice it each it in [five, 6] parallel 2 as all\n  out.print json.text(all)\n}\n",
    );
    for way in ["threads", "processes", "turns"] {
        let _ = std::fs::remove_file(scratch.0.join("heard"));
        let ran = cotl(&scratch, &["run", "--parallel", way, "a.cotl"]);
        assert_eq!(out(&ran), "[10, 12]\n", "{way}: {}", err(&ran));
        assert_eq!(scratch.heard().matches("started").count(), 1, "{way}");
    }
}

/// What a script prints of two uses that fail, one after the other: the second is
/// one that nothing is asked for any more.
fn of_two(name: &str, pack: &str) -> (String, String, String) {
    let scratch = Scratch::new(name);
    scratch.file("db.json", pack);
    scratch.file(
        "a.cotl",
        &script(
            "  for n in [\"1\", \"2\"] {\n    db.query n else { out.print f\"{failed.code}: {failed.message}\" }\n  }\n",
        ),
    );
    let ran = cotl(&scratch, &["run", "a.cotl"]);
    assert_eq!(ran.status.code(), Some(0), "{name}: {}", err(&ran));
    let printed = out(&ran);
    let mut lines = printed.lines();
    let (one, two) = (lines.next(), lines.next());
    let heard = scratch.heard();
    assert!(heard.matches("started").count() <= 1, "{name}: {heard}");
    (
        one.expect("a line").to_owned(),
        two.expect("a line").to_owned(),
        err(&ran),
    )
}

#[test]
fn a_program_that_does_wrong_fails_the_use_and_is_not_started_again() {
    let of_db = "refused: the program of the pack `db`: ";
    for (name, steps, says) in [
        (
            "no-hello",
            "say '{\"kind\": \"event\", \"name\": \"x\"}'; rest\n",
            "its first line is no `hello`",
        ),
        (
            "no-json",
            "say 'ready'; rest\n",
            "its first line is no `hello`: ",
        ),
        (
            "protocol",
            "say '{\"kind\": \"hello\", \"protocol\": 7, \"pack\": \"db\", \"version\": 1}'; rest\n",
            "it speaks the protocol 7, and this host speaks 0",
        ),
        (
            "version",
            "say '{\"kind\": \"hello\", \"protocol\": 0, \"pack\": \"db\", \"version\": 2}'; rest\n",
            "it gives version 2 of the pack `db`, and the file of the pack is of version 1",
        ),
        (
            "other",
            "say '{\"kind\": \"hello\", \"protocol\": 0, \"pack\": \"dc\", \"version\": 1}'; rest\n",
            "it gives the pack \"dc\", and the file of the pack is of `db`",
        ),
        ("ends", "exit 0\n", "its output ended before its `hello`"),
        (
            "ends-later",
            "hello; hear; hear; exit 0\n",
            "its output has ended, and it can say no more of a call or of a stream",
        ),
    ] {
        let (one, two, errors) = of_two(name, &db(steps));
        assert!(one.starts_with(&format!("{of_db}{says}")), "{name}: {one}");
        assert_eq!(one, two, "{name}");
        assert_eq!(errors, "", "{name}");
    }
    // One that cannot be started, by a path and by a name.
    for (name, program) in [("path", "./gone"), ("name", "no-such-program-of-cotl")] {
        let (one, two, _) = of_two(name, &pack("db", &[program]));
        assert!(one.starts_with("no_program: the pack `db`: "), "{one}");
        assert_eq!(one, two);
    }
}

#[test]
fn a_hello_is_waited_for_no_longer_than_5_s() {
    let began = Instant::now();
    let (one, two, _) = of_two("late", &db("rest\n"));
    assert_eq!(
        one,
        "refused: the program of the pack `db`: no `hello` came within 5 s"
    );
    assert_eq!(one, two);
    assert!(began.elapsed() >= Duration::from_secs(5));
}

#[test]
fn a_program_that_reads_no_more_fails_what_it_was_not_told() {
    let scratch = Scratch::new("closed");
    // It answers the first call and closes its input, and its output stays open.
    scratch.file(
        "db.json",
        &db(
            "hello; hear; hear; exec 0<&-; say '{\"kind\": \"done\", \"call\": 1}'\n\
             sleep 1; say '{\"kind\": \"event\", \"name\": \"x\"}'; exec sleep 60\n",
        ),
    );
    scratch.file(
        "a.cotl",
        &script("  db.query \"1\"\n  db.query \"2\" else { out.print f\"{failed.code}: {failed.message}\" }\n"),
    );
    let ran = cotl(&scratch, &["run", "a.cotl"]);
    assert_eq!(
        out(&ran),
        "refused: the program of the pack `db`: it has closed its input, and can be told no call\n",
        "{}",
        err(&ran)
    );
}

#[test]
fn a_call_that_the_program_did_not_take_as_a_whole_fails() {
    let scratch = Scratch::new("cut");
    // The second call is longer than a pipe holds, and waits when the program closes
    // its input. The program could say nothing of it, and goes on for a while.
    scratch.file(
        "db.json",
        &db(
            "hello; hear; hear; say '{\"kind\": \"done\", \"call\": 1}'\n\
             sleep 0.3; exec 0<&-; exec sleep 6\n",
        ),
    );
    scratch.file(
        "a.cotl",
        &script(
            "  db.query \"1\"\n  let long = join([\"0123456789\" for n in range(50000)], \"\")\n  db.query long else { out.print f\"{failed.code}: {failed.message}\" }\n",
        ),
    );
    let ran = cotl(&scratch, &["run", "a.cotl"]);
    assert_eq!(
        out(&ran),
        "refused: the program of the pack `db`: it has closed its input, and can be told no call\n",
        "{}",
        err(&ran)
    );
}

#[test]
fn a_line_that_is_no_text_fails_each_use_that_waits() {
    let scratch = Scratch::new("bytes");
    // Two uses wait, and the line names neither. Another try would do the action
    // again, so there is none, and `else` takes the failure. The program stays.
    scratch.file(
        "db.json",
        &db("hello; hear; hear; hear; printf '\\377\\n'\nhear; say '{\"kind\": \"done\", \"call\": 3, \"gives\": 3}'; rest\n"),
    );
    scratch.file(
        "a.cotl",
        &script(
            "  db.query n retry 2 each n in [\"1\", \"2\"] concurrent 2 else {\n    out.print f\"{failed.code}: {failed.message}\"\n  }\n  db.query \"3\" as gave\n  out.print gave\n",
        ),
    );
    let ran = cotl(&scratch, &["run", "a.cotl"]);
    assert_eq!(
        out(&ran),
        "not_text: the program of the pack `db`: a line of what the program wrote is not UTF-8, and what it says is lost\n3\n",
        "{}",
        err(&ran)
    );
    assert_eq!(scratch.heard().matches("\"kind\": \"call\"").count(), 3);
}

#[test]
fn a_line_that_is_no_text_fails_the_use_that_its_beginning_names() {
    let scratch = Scratch::new("named");
    // Two uses wait. An event that is no text is about neither, and the answer that is
    // none is about the second.
    scratch.file(
        "db.json",
        &db("hello; hear; hear; hear\n\
             printf '{\"kind\": \"event\", \"name\": \"\\377\"}\\n'\n\
             printf '{\"kind\": \"done\", \"call\": 2, \"gives\": \"\\377\"}\\n'\n\
             say '{\"kind\": \"done\", \"call\": 1, \"gives\": \"one\"}'; rest\n"),
    );
    scratch.file(
        "a.cotl",
        "place run pack \"db.json\"\n\naction main() {\n  asked n each n in [\"1\", \"2\"] concurrent 2 as got\n  out.print json.text(got)\n}\n\naction asked(n) {\n  db.query n as gave else { return failed.code }\n  return gave\n}\n",
    );
    let ran = cotl(&scratch, &["run", "a.cotl"]);
    assert_eq!(out(&ran), "[\"one\", \"not_text\"]\n", "{}", err(&ran));
    assert_eq!(
        err(&ran),
        "cotl run: a line of the program of the pack `db` is passed over: a line of what the program wrote is not UTF-8\n"
    );
}

#[test]
fn a_program_that_ended_answers_nothing_more_whoever_holds_its_output() {
    let scratch = Scratch::new("left");
    // What it started holds the pipe for longer than the test waits. Its last line
    // has no end, and is read.
    scratch.file(
        "db.json",
        &db("hello; hear; hear; sleep 300 &\nprintf '{\"kind\": \"done\", \"call\": 1, \"gives\": 1}'\n"),
    );
    scratch.file(
        "a.cotl",
        &script(
            "  db.query \"1\" as gave\n  out.print gave\n  db.query \"2\" else { out.print failed.code }\n",
        ),
    );
    let ran = tool(&scratch, &["run", "a.cotl"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .started()
        .ended_within(Duration::from_secs(60));
    assert_eq!(out(&ran), "1\nrefused\n", "{}", err(&ran));
}

#[test]
fn a_program_that_was_not_there_is_not_looked_for_again() {
    let scratch = Scratch::new("later");
    scratch.file("db.json", &pack("db", &["./db-pack"]));
    scratch.file(
        "a.cotl",
        &script(
            "  for n in [\"1\", \"2\"] {\n    db.query n else { out.print failed.code }\n    proc.run [\"sh\", \"-c\", \"(echo '#!/bin/sh'; echo touch started) > db-pack; chmod +x db-pack\"]\n  }\n",
        ),
    );
    let ran = cotl(&scratch, &["run", "a.cotl"]);
    assert_eq!(out(&ran), "no_program\nno_program\n", "{}", err(&ran));
    assert!(!scratch.0.join("started").exists());
}

#[test]
fn a_line_that_answers_no_call_is_passed_over() {
    let scratch = Scratch::new("over");
    scratch.file(
        "db.json",
        &db("hello; hear; hear\n\
             say '{\"kind\": \"event\", \"name\": \"db.changed\"}'\n\
             say '{\"kind\": \"event\", \"name\": \"db.changed\", \"event\": \"e1\"}'; hear\n\
             say '{\"kind\": \"done\", \"call\": 9}'\n\
             say 'no json'\n\
             say '{\"kind\": \"done\", \"call\": 1, \"gives\": 1}'\n\
             say '{\"kind\": \"done\", \"call\": 1, \"gives\": 2}'; rest\n"),
    );
    scratch.file(
        "a.cotl",
        &script("  db.query \"1\" as one\n  out.print one\n"),
    );
    let ran = cotl(&scratch, &["run", "a.cotl"]);
    assert_eq!(out(&ran), "1\n", "{}", err(&ran));
    assert!(
        scratch
            .heard()
            .contains("{\"kind\": \"answer\", \"event\": \"e1\", \"refused\": true}\nended\n"),
        "{}",
        scratch.heard()
    );
    // Each kind of line is told of once, and what is said twice of a call is not.
    let told = err(&ran);
    let begins = "cotl run: a line of the program of the pack `db` is passed over: ";
    let lines: Vec<&str> = told.lines().collect();
    assert_eq!(lines.len(), 3, "{told}");
    assert!(lines.iter().all(|line| line.starts_with(begins)), "{told}");
    assert!(lines[0].ends_with("a script takes no events"), "{told}");
    assert!(
        lines[1].ends_with("it says what became of a call that the host did not make"),
        "{told}"
    );
}

/// The place `run` with small limits.
const SMALL: &str =
    r#"{"place": "small", "level": 3, "packs": ["out"], "limits": {"text": 1000, "list": 10}}"#;

#[test]
fn an_answer_that_passes_a_limit_fails_its_use() {
    // A list that is longer than the place lets one be, and a line that is longer
    // than a text, which names no call that the host could read. No `else` takes the
    // failure, and a deferred step uses the program still.
    let long = "$(printf '%02000d' 0)";
    for (name, answer, says) in [
        (
            "list",
            "'{\"kind\": \"done\", \"call\": 1, \"gives\": [1,2,3,4,5,6,7,8,9,10,11,12]}'"
                .to_owned(),
            "the line passes a limit of the place: 12 elements are over the limit of 10",
        ),
        (
            "line",
            format!(
                "\"{{\\\"kind\\\": \\\"done\\\", \\\"call\\\": 1, \\\"gives\\\": \\\"{long}\\\"}}\""
            ),
            "and what it says is lost",
        ),
    ] {
        let scratch = Scratch::new(&format!("limit-{name}"));
        scratch.file("small.json", SMALL);
        let steps = format!(
            "hello; hear; hear; say {answer}\nhear; say '{{\"kind\": \"done\", \"call\": 2, \"gives\": 3}}'; rest\n"
        );
        scratch.file("db.json", &db(&steps));
        scratch.file(
            "a.cotl",
            &script(
                "  defer {\n    db.query \"2\" as gave\n    out.print gave\n  }\n  db.query \"1\" else { out.print \"taken\" }\n",
            ),
        );
        let words = [
            "run",
            "--place",
            "small.json",
            "--pack",
            "db.json",
            "a.cotl",
        ];
        let ran = cotl(&scratch, &words);
        assert_eq!(
            (ran.status.code(), out(&ran).as_str()),
            (Some(1), "3\n"),
            "{}",
            err(&ran)
        );
        let told = err(&ran);
        let begins = "a.cotl:8: limit: the program of the pack `db`: ";
        assert!(told.starts_with(begins) && told.contains(says), "{told}");
        assert_eq!(told.lines().count(), 1, "{told}");
    }
}

#[test]
fn a_second_signal_ends_the_program_at_once() {
    // The second signal comes while the program has its time to end by the end of its
    // input, or while a deferred step waits for it. TERM does not end this program.
    for (nth, name, deferred) in [
        (1, "signal", ""),
        (3, "signal-deferred", "  defer {\n    db.close\n  }\n"),
    ] {
        let scratch = Scratch::new(name);
        let time = own_time(nth);
        scratch.file(
            "db.json",
            &db(&format!(
                "hello; hear; hear; say '{{\"kind\": \"done\", \"call\": 1}}'; trap '' TERM; sleep {time}\n"
            )),
        );
        scratch.file(
            "a.cotl",
            &script(&format!(
                "{deferred}  db.query \"1\"\n  out.print \"asked\"\n  db.query \"2\"\n"
            )),
        );
        let mut run = tool(&scratch, &["run", "a.cotl"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .started();
        assert_eq!(run.printed().line(), "asked\n");
        let began = Instant::now();
        let signal = |to: u32| {
            let to = i32::try_from(to).expect("the number of a process");
            // SAFETY: `kill` sends a signal to a process of this test, which it has not
            // awaited yet, and touches no memory.
            assert_eq!(unsafe { libc::kill(to, libc::SIGTERM) }, 0);
        };
        signal(run.id());
        std::thread::sleep(Duration::from_millis(300));
        assert_ne!(running(&time), "", "{name}");
        signal(run.id());
        let ended = run.ended();
        assert!(
            began.elapsed() < Duration::from_secs(4),
            "{name}: {ended:?}"
        );
        assert_eq!(
            ended.status.code(),
            Some(128 + libc::SIGTERM),
            "{name}: {ended:?}"
        );
        assert_eq!(running_as(&format!("sleep {time}")), "", "{name}");
    }
}

#[test]
fn a_program_that_stays_is_ended_with_the_run() {
    let scratch = Scratch::new("stays");
    // The end of its input does not end it, and TERM does, for all of its group.
    let time = own_time(2);
    scratch.file(
        "db.json",
        &db(&format!(
            "hello; hear; hear; say '{{\"kind\": \"done\", \"call\": 1}}'; sleep {time} & wait\n"
        )),
    );
    scratch.file("a.cotl", &script("  db.query \"1\"\n"));
    let began = Instant::now();
    let ran = cotl(&scratch, &["run", "a.cotl"]);
    assert_eq!((ran.status.code(), err(&ran).as_str()), (Some(0), ""));
    let took = began.elapsed();
    assert!(
        took >= Duration::from_secs(5) && took < Duration::from_secs(9),
        "{took:?}"
    );
    assert_eq!(running_as(&format!("sleep {time}")), "");
}

/// The findings of a file, each from its line on.
fn found(output: &Output, file: &str) -> String {
    let lines = out(output);
    let lines = lines.lines().filter_map(|line| line.strip_prefix(file));
    lines.map(|line| format!("{line}\n")).collect()
}

#[test]
fn a_place_of_the_command_line_takes_the_packs_of_the_command_line() {
    let scratch = Scratch::new("narrow");
    scratch.file(
        "db.json",
        &db("hello; hear; hear; say '{\"kind\": \"done\", \"call\": 1, \"gives\": 1}'; rest\n"),
    );
    scratch.file(
        "narrow.json",
        r#"{"place": "narrow", "level": 3, "packs": ["out"]}"#,
    );
    scratch.file(
        "a.cotl",
        &script("  db.query \"1\" as one\n  out.print one\n"),
    );
    let both = ["--place", "narrow.json", "--pack", "db.json"];
    let ran = cotl(&scratch, &[&["run"][..], &both, &["a.cotl"]].concat());
    assert_eq!(out(&ran), "1\n", "{}", err(&ran));
    // Each command that reads the file reads it there.
    for command in ["check", "effects", "describe"] {
        let read = cotl(&scratch, &[&[command][..], &both, &["a.cotl"]].concat());
        assert_eq!(read.status.code(), Some(0), "{command}: {}", out(&read));
    }
    // Without `--pack` the script brings the program, which a place does not let it.
    let says = ":1:16: error not_here: the file `db.json` cannot be taken as a pack: with `--place` a script takes the packs of `--pack` alone\n";
    let ran = cotl(&scratch, &["run", "--place", "narrow.json", "a.cotl"]);
    assert_eq!(ran.status.code(), Some(2));
    assert!(
        err(&ran).starts_with(&format!("a.cotl{says}")),
        "{}",
        err(&ran)
    );
    let checked = cotl(&scratch, &["check", "--place", "narrow.json", "a.cotl"]);
    assert_eq!(found(&checked, "a.cotl"), says);
    // What the place does not mount is not there.
    scratch.file(
        "b.cotl",
        &script("  db.query \"1\"\n  proc.run [\"true\"]\n"),
    );
    let ran = cotl(&scratch, &[&["run"][..], &both, &["b.cotl"]].concat());
    assert_eq!(ran.status.code(), Some(2));
    assert!(
        err(&ran).starts_with("b.cotl:5:3: error not_here: "),
        "{}",
        err(&ran)
    );
    // A place that the line names goes with the packs of the line.
    scratch.file(
        "c.cotl",
        "place \"narrow.json\" pack \"db.json\"\n\naction main() {\n  db.query \"1\" as one\n  out.print one\n}\n",
    );
    let ran = cotl(&scratch, &["run", "c.cotl"]);
    assert_eq!(out(&ran), "1\n", "{}", err(&ran));
    let checked = cotl(&scratch, &["check", "c.cotl"]);
    assert_eq!(out(&checked), "ok: 1 file\n");
    // A place that has more than `run` is none for a script, with a pack or without.
    scratch.file(
        "wide.json",
        r#"{"place": "wide", "level": 3, "packs": ["out"], "keeps": true}"#,
    );
    let ran = cotl(
        &scratch,
        &["run", "--place", "wide.json", "--pack", "db.json", "a.cotl"],
    );
    assert_eq!(ran.status.code(), Some(2));
    assert!(err(&ran).contains("it keeps"), "{}", err(&ran));
}

#[test]
fn a_pack_that_no_script_can_take_is_told_and_nothing_is_done() {
    let scratch = Scratch::new("refused");
    let plain = r#"{"pack": "db", "version": 1, "actions": [{"name": "db.query"}]}"#;
    let taken =
        r#"{"pack": "db", "version": 1, "program": ["x"], "actions": [{"name": "out.print"}]}"#;
    scratch.file("a.cotl", "action main() {\n  out.print \"done\"\n}\n");
    scratch.file(
        "b.cotl",
        "place run pack \"db.json\"\naction main() {\n  out.print \"done\"\n}\n",
    );
    for (text, why) in [
        (plain, "names no `program`"),
        (taken, "out.print"),
        (
            &pack("db", &["bin/db"]),
            "`bin/db` is a path from no folder: `./bin/db`",
        ),
        (&pack("db", &[]), "program"),
        ("{}", "`pack` is missing"),
    ] {
        scratch.file("db.json", text);
        let option = cotl(&scratch, &["run", "--pack", "db.json", "a.cotl"]);
        assert_eq!(
            (option.status.code(), out(&option).as_str()),
            (Some(2), ""),
            "{text}"
        );
        assert!(err(&option).contains(why), "{text}: {}", err(&option));
        // The same is found at the line that names it, by the host and by `check`.
        let line = cotl(&scratch, &["run", "b.cotl"]);
        assert_eq!(
            (line.status.code(), out(&line).as_str()),
            (Some(2), ""),
            "{text}"
        );
        assert!(
            err(&line).starts_with("b.cotl:1:16: error not_here: "),
            "{}",
            err(&line)
        );
        let checked = cotl(&scratch, &["check", "b.cotl"]);
        assert_eq!(checked.status.code(), Some(1), "{text}");
        assert!(
            out(&checked).starts_with("b.cotl:1:16: error not_here: "),
            "{}",
            out(&checked)
        );
        assert!(out(&checked).contains(why), "{text}: {}", out(&checked));
    }
    // A name of the host is not the pack's to give, also where the place leaves it
    // out: the host does an action by its name, and would do its own.
    scratch.file(
        "out.json",
        r#"{"place": "out", "level": 3, "packs": ["out"]}"#,
    );
    scratch.file(
        "db.json",
        r#"{"pack": "db", "version": 1, "program": ["x"], "actions": [{"name": "proc.run", "main": "command", "params": {"type": "object", "properties": {"command": {}}}}]}"#,
    );
    scratch.file(
        "c.cotl",
        "action main() {\n  proc.run [\"touch\", \"heard\"]\n}\n",
    );
    scratch.file(
        "r.cotl",
        "place serve pack \"db.json\"\non clock.tick 1ms {\n  proc.run [\"touch\", \"heard\"]\n}\n",
    );
    for words in [
        ["run", "--place", "out.json", "--pack", "db.json", "c.cotl"].as_slice(),
        &["serve", "--place", "out.json", "r.cotl", "--", "true"],
        &["check", "--place", "out.json", "r.cotl"],
    ] {
        let done = cotl(&scratch, words);
        let said = out(&done) + &err(&done);
        assert!(!done.status.success(), "{words:?}: {said}");
        assert!(
            said.contains("the packs `proc` and `db` both have `proc.run`, and the place `"),
            "{words:?}: {said}"
        );
        assert_eq!(scratch.heard(), "");
        assert!(!scratch.0.join("heard").exists(), "{words:?}");
    }
    // Two packs of one name.
    scratch.file("db.json", &pack("db", &["x"]));
    scratch.file("too.json", &pack("db", &["x"]));
    let two = cotl(
        &scratch,
        &["run", "--pack", "db.json", "--pack", "too.json", "a.cotl"],
    );
    assert_eq!(
        (two.status.code(), out(&two).as_str()),
        (Some(2), ""),
        "{}",
        err(&two)
    );
}

/// This host gained its pack `ask` after 0.1.0. A pack of a program that has its name, or a
/// name of it, was taken before, and is taken still.
#[test]
fn a_pack_that_has_the_name_of_a_later_one_stands_in_its_place() {
    let scratch = Scratch::new("gives-way");
    let steps = r#"say '{"kind": "hello", "protocol": 0, "pack": "NAME", "version": 1}'; hear; hear; say '{"kind": "done", "call": 1, "gives": "theirs"}'; rest"#;
    let text = "action main() {\n  ask.confirm \"Go?\" as said\n  out.print said\n}\n";
    for name in ["ask", "mine"] {
        let steps = steps.replace("NAME", name);
        let program = ["sh", "-c", &format!("{PROGRAM}{steps}"), "sh", "./heard"];
        let theirs = pack(name, &program).replace(
            &format!(r#"{{"name": "{name}.query""#),
            r#"{"name": "ask.confirm""#,
        );
        scratch.file("theirs.json", &theirs);
        let named = format!("place run pack \"theirs.json\"\n\n{text}");
        scratch.file("named.cotl", &named);
        scratch.file("plain.cotl", text);
        for words in [
            &["run", "named.cotl"][..],
            &["run", "--pack", "theirs.json", "plain.cotl"],
        ] {
            let ran = cotl(&scratch, words);
            assert_eq!(
                (ran.status.code(), out(&ran).as_str(), err(&ran).as_str()),
                (Some(0), "theirs\n", ""),
                "{name}: {words:?}"
            );
        }
        for words in [&["check", "named.cotl"][..], &["effects", "named.cotl"]] {
            let told = cotl(&scratch, words);
            assert_eq!(told.status.code(), Some(0), "{name}: {}", err(&told));
        }
        // What stands beside it in the pack of the host is not there then.
        let of_ours = named.replace("ask.confirm", "ask.text");
        scratch.file("ours.cotl", &of_ours);
        let told = cotl(&scratch, &["check", "ours.cotl"]);
        assert_eq!(told.status.code(), Some(1), "{name}: {}", out(&told));
        let why = match name {
            "ask" => "the pack `ask` here is the one that was given",
            _ => {
                "the pack `ask` of this host is left out: the pack `mine`, which was given, has `ask.confirm` as well"
            }
        };
        assert!(out(&told).contains(why), "{name}: {}", out(&told));
    }
    // A place that a person wrote says which packs it means, and two of them with one name of
    // an action do not go together.
    scratch.file(
        "place.json",
        r#"{"place": "mine", "level": 3, "packs": ["out", "ask"]}"#,
    );
    let words = ["run", "--place", "place.json", "--pack", "theirs.json"];
    let told = cotl(&scratch, &[&words[..], &["plain.cotl"]].concat());
    assert_eq!(told.status.code(), Some(2), "{}", out(&told));
    assert!(err(&told).contains("ask.confirm"), "{}", err(&told));
}

#[test]
fn the_events_and_the_facts_of_a_program_are_not_there() {
    let scratch = Scratch::new("facts");
    scratch.file("db.json", &pack("db", &["x"]));
    let hint = "hint: a script takes the actions and the streams of a pack that comes from a program, and none of its other facts and its events";
    for (name, text, at) in [
        ("fact.cotl", script("  out.print db.size\n"), ":4:13:"),
        (
            "event.cotl",
            "place run pack \"db.json\"\non db.changed {\n}\n".to_owned(),
            ":2:",
        ),
    ] {
        scratch.file(name, &text);
        let checked = cotl(&scratch, &["check", name]);
        assert_eq!(checked.status.code(), Some(1), "{name}");
        let said = out(&checked);
        assert!(said.starts_with(&format!("{name}{at}")), "{said}");
        assert!(said.contains(" error not_here: "), "{said}");
        assert!(said.contains(hint), "{said}");
    }
}

#[test]
fn effects_names_the_program_as_the_pack_writes_it() {
    let scratch = Scratch::new("effects");
    scratch.file("db.json", &pack("db", &["./db-pack", "-u"]));
    scratch.file("a.cotl", &script("  db.query \"1\"\n  db.close\n"));
    let listed = cotl(&scratch, &["effects", "a.cotl"]);
    assert_eq!(
        out(&listed),
        "a.cotl:4: starts, reads: db.query \"1\"; in main; at most 1; program [\"./db-pack\", \"-u\"]\n\
         a.cotl:5: starts, writes: db.close; in main; at most 1; program [\"./db-pack\", \"-u\"]\n"
    );
    let listed = out(&cotl(&scratch, &["effects", "--json", "a.cotl"]));
    let is_use = |line: &&str| line.starts_with("{\"kind\": \"effect\"");
    let first = listed.lines().find(is_use).unwrap_or_default();
    assert!(
        first.contains(r#""effect": ["starts", "reads"], "program": ["./db-pack", "-u"], "#),
        "{first}"
    );
    // So it is where the place lists the pack and no other.
    scratch.file("c.cotl", "action main() {\n  db.close\n}\n");
    scratch.file(
        "one.json",
        r#"{"place": "one", "level": 3, "packs": ["db"]}"#,
    );
    let words = ["--place", "one.json", "--pack", "db.json", "c.cotl"];
    let listed = cotl(&scratch, &[&["effects"], &words[..]].concat());
    assert_eq!(
        out(&listed),
        "c.cotl:2: starts, writes: db.close; in main; at most 1; program [\"./db-pack\", \"-u\"]\n",
        "{}",
        err(&listed)
    );
    // An action of the host itself has no such field.
    scratch.file("b.cotl", "action main() {\n  out.print \"1\"\n}\n");
    let listed = out(&cotl(&scratch, &["effects", "--json", "b.cotl"]));
    assert!(!listed.contains("program"), "{listed}");
}

#[test]
fn a_place_or_a_pack_that_cannot_be_read_ends_the_command() {
    let scratch = Scratch::new("unread");
    scratch.file("db.json", &pack("db", &["x"]));
    scratch.file(
        "out.json",
        r#"{"place": "out", "level": 3, "packs": ["out"]}"#,
    );
    scratch.file("a.cotl", &script("  db.query \"1\"\n"));
    for (options, says) in [
        (
            ["--place", "gone.json", "--pack", "db.json"],
            "cotl: gone.json: ",
        ),
        (
            ["--place", "out.json", "--pack", "gone.json"],
            "cotl: gone.json: ",
        ),
        (
            ["--place", "db.json", "--pack", "db.json"],
            "cotl: db.json: ",
        ),
        (
            ["--place", "out.json", "--pack", "out.json"],
            "cotl: out.json: ",
        ),
    ] {
        for command in ["check", "effects", "describe"] {
            let read = cotl(&scratch, &[&[command][..], &options, &["a.cotl"]].concat());
            assert_eq!(
                read.status.code(),
                Some(2),
                "{command} {options:?}: {}",
                out(&read)
            );
            assert_eq!(out(&read), "", "{command} {options:?}");
            assert!(
                err(&read).starts_with(says),
                "{command} {options:?}: {}",
                err(&read)
            );
        }
    }
}

#[test]
fn a_host_of_rules_passes_over_the_program_of_a_pack() {
    let scratch = Scratch::new("serve");
    // The program of the pack would say that it was started, into `heard`.
    scratch.file("db.json", &db("hello; rest\n"));
    scratch.file(
        "rules.cotl",
        "place serve pack \"db.json\"\non db.changed {\n  db.close\n  out.print \"changed\"\n}\n",
    );
    let source = format!(
        "{PROGRAM}hello; hear; say '{{\"kind\": \"event\", \"name\": \"db.changed\"}}'; hear\n\
         say '{{\"kind\": \"done\", \"call\": 1}}'; exec 1>&-; rest\n"
    );
    let words = [
        "serve",
        "rules.cotl",
        "--",
        "sh",
        "-c",
        &source,
        "sh",
        "served",
    ];
    let served = cotl(&scratch, &words);
    assert_eq!(out(&served), "changed\n", "{}", err(&served));
    assert_eq!(scratch.heard(), "");
    let checked = cotl(&scratch, &["check", "rules.cotl"]);
    assert_eq!(out(&checked), "ok: 1 file\n");
    // Its actions are asked of the source, and no program is named with them.
    let listed = out(&cotl(&scratch, &["effects", "rules.cotl"]));
    assert!(
        listed.starts_with("rules.cotl:3: writes: db.close; "),
        "{listed}"
    );
    assert!(!listed.contains("program"), "{listed}");
}

/// Whose place the file of a place is, with packs beside it (RFC 0018, "The file of a
/// place with packs beside it").
#[test]
fn the_file_of_a_place_with_packs_is_of_the_host_that_takes_them() {
    let scratch = Scratch::new("whose");
    scratch.file("db.json", &pack("db", &["x"]));
    scratch.file("dc.json", &pack("dc", &["x"]));
    let door = r#"{"pack": "door", "version": 1, "actions": [{"name": "door.open"}], "events": [{"name": "knock"}], "facts": [{"name": "door.size"}]}"#;
    scratch.file("door.json", door);
    for (name, packs, more) in [
        ("own", "\"db\"", ""),
        ("own_two", "\"door\", \"db\"", ""),
        ("own_door", "\"door\"", ""),
        ("ours", "\"out\"", ""),
        ("keeps", "\"out\"", ", \"keeps\": true"),
        ("other", "\"out\", \"attic\"", ""),
    ] {
        let place = format!(r#"{{"place": "{name}", "level": 3, "packs": [{packs}]{more}}}"#);
        scratch.file(&format!("{name}.json"), &place);
    }
    scratch.file("fact.cotl", "action main() {\n  let n = db.size\n}\n");
    scratch.file("size.cotl", "action main() {\n  let n = door.size\n}\n");
    scratch.file("plain.cotl", "action main() {\n  out.print \"1\"\n}\n");
    scratch.file("query_one.cotl", "action main() {\n  db.query \"1\"\n}\n");
    scratch.file("rule.cotl", "on knock {\n}\n");
    scratch.file(
        "query.cotl",
        "action main() {\n  db.query \"1\"\n  dc.query \"2\"\n}\n",
    );
    for (place, packs, file, status) in [
        // The place lists the packs, and one of them has no program: it is of a host
        // that has them, with their facts, and without the packs of this tool.
        ("own_door.json", vec!["door.json"], "size.cotl", 0),
        ("own_door.json", vec!["door.json"], "plain.cotl", 1),
        ("own_two.json", vec!["db.json", "door.json"], "fact.cotl", 0),
        ("own_two.json", vec!["db.json", "door.json"], "rule.cotl", 0),
        // Each has a program, so `cotl run` starts it, and no fact comes from one.
        ("own.json", vec!["db.json"], "query_one.cotl", 0),
        ("own.json", vec!["db.json"], "fact.cotl", 1),
        ("own.json", vec!["db.json"], "plain.cotl", 1),
        // It lists none of them. One without a program is the source of rules.
        ("ours.json", vec!["door.json"], "rule.cotl", 0),
        // One with a program, or several, are those of a script.
        ("ours.json", vec!["db.json"], "plain.cotl", 0),
        ("ours.json", vec!["db.json"], "fact.cotl", 1),
        ("ours.json", vec!["db.json", "dc.json"], "query.cotl", 0),
        // `cotl run` keeps nothing.
        ("keeps.json", vec!["door.json"], "rule.cotl", 0),
    ] {
        let mut words = vec!["check", "--place", place];
        for pack in &packs {
            words.extend(["--pack", pack]);
        }
        words.push(file);
        let checked = cotl(&scratch, &words);
        assert_eq!(
            checked.status.code(),
            Some(status),
            "{words:?}: {}{}",
            out(&checked),
            err(&checked)
        );
    }
    // A pack that the place lists and that no host has.
    let words = [
        "check",
        "--place",
        "other.json",
        "--pack",
        "db.json",
        "plain.cotl",
    ];
    let checked = cotl(&scratch, &words);
    assert_eq!(
        (checked.status.code(), err(&checked).as_str()),
        (
            Some(2),
            "cotl: other.json: the place `other` mounts the pack `attic`, which was not given\n"
        )
    );
}

/// A pack whose program is a shell that does the steps, with an action that takes bytes and
/// gives some.
fn blobs(steps: &str) -> String {
    let more = r#"takes() { printf ' %s\n' "$(dd bs=1 count="$1" 2> /dev/null | od -An -v -tx1 | xargs)" >> "$heard"; }
blobs() { say '{"kind": "hello", "protocol": 0, "pack": "blob", "version": 1, "bytes": true}'; }
"#;
    let program = [
        "sh",
        "-c",
        &format!("{PROGRAM}{more}{steps}"),
        "sh",
        "./heard",
    ];
    format!(
        r#"{{"pack": "blob", "version": 1, "program": {program:?},
 "actions": [{{"name": "blob.turn", "main": "of", "effect": ["reads"],
   "params": {{"type": "object", "properties": {{"of": {{"type": "string", "contentEncoding": "base64"}}}}, "required": ["of"]}},
   "gives": {{"type": "string", "contentEncoding": "base64"}}}}]}}"#
    )
}

/// The program of a pack has the same protocol as a source: where it says so, bytes go behind
/// the line, also those of a call that was held back until the program said it.
#[test]
fn bytes_go_to_a_program_and_from_it_as_they_are() {
    let scratch = Scratch::new("raw");
    let steps = r#"blobs; hear
hear; takes 3; say '{"kind": "done", "call": 1, "gives": {"$at": 0}, "bytes": [4]}'; printf '\n{}\n'
hear; takes 1; say '{"kind": "done", "call": 2, "gives": {"$at": 1}, "bytes": [1]}'; printf 'x'
hear; takes 1; say '{"kind": "done", "call": 3, "gives": "AQI="}'
rest"#;
    scratch.file("db.json", &blobs(steps));
    scratch.file(
        "raw.cotl",
        &script(
            r#"  blob.turn x"0aff00" as back
  out.print hex.encode(back)
  blob.turn x"01" as none_there else { out.print failed.message }
  blob.turn x"02" as last
  out.print hex.encode(last)
"#,
        ),
    );
    let ran = cotl(&scratch, &["run", "raw.cotl"]);
    assert_eq!(
        (ran.status.code(), out(&ran).as_str(), err(&ran).as_str()),
        (
            Some(0),
            "0a7b7d0a\nwhat came is the piece 1 of the bytes, counted from 0, and 1 piece came\n0102\n",
            ""
        )
    );
    assert_eq!(
        scratch.heard(),
        r#"started
{"kind": "watches", "watches": [], "bytes": true, "limits": {"text": 67108864}}
{"kind": "call", "call": 1, "do": "blob.turn", "with": {"of": {"$at": 0}}, "bytes": [3]}
 0a ff 00
{"kind": "call", "call": 2, "do": "blob.turn", "with": {"of": {"$at": 0}}, "bytes": [1]}
 01
{"kind": "call", "call": 3, "do": "blob.turn", "with": {"of": {"$at": 0}}, "bytes": [1]}
 02
ended
"#
    );
}

/// A program that may write bytes and writes a line of which nobody knows how many follow is
/// heard no more: what it is asked fails, and its input ends.
#[test]
fn a_program_that_goes_astray_is_gone() {
    for (name, hello, line, why) in [
        ("no-json", "blobs", "say 'no JSON'", "no object of JSON"),
        (
            "no-list",
            "blobs",
            r#"say '{"kind": "done", "call": 1, "gives": {"$at": 0}, "bytes": {}}'"#,
            "no list of lengths",
        ),
        // One that did not say the word goes on.
        (
            "no-word",
            r#"say '{"kind": "hello", "protocol": 0, "pack": "blob", "version": 1}'"#,
            "say 'no JSON'",
            "",
        ),
    ] {
        let scratch = Scratch::new(&format!("astray-{name}"));
        let steps = format!(
            "{hello}; hear; hear; {line}; say '{{\"kind\": \"done\", \"call\": 1, \"gives\": \"AQI=\"}}'; rest"
        );
        scratch.file("db.json", &blobs(&steps));
        scratch.file(
            "raw.cotl",
            &script(
                "  blob.turn x\"01\" as back else { script.fail f\"{failed.code}: {failed.message}\" }\n  out.print hex.encode(back)\n",
            ),
        );
        let ran = cotl(&scratch, &["run", "raw.cotl"]);
        if why.is_empty() {
            assert_eq!(
                (ran.status.code(), out(&ran).as_str()),
                (Some(0), "0102\n"),
                "{}",
                err(&ran)
            );
        } else {
            assert_eq!(
                (ran.status.code(), out(&ran).as_str()),
                (Some(1), ""),
                "{}",
                err(&ran)
            );
            assert!(err(&ran).contains(why), "{name}: {}", err(&ran));
        }
        assert!(scratch.heard().ends_with("ended\n"), "{}", scratch.heard());
    }
}

/// A pack whose program is a shell that does the steps, with a stream of texts and one of bytes,
/// and a fact that is no stream.
fn rows(steps: &str) -> String {
    let program = ["sh", "-c", &format!("{PROGRAM}{steps}"), "sh", "./heard"];
    format!(
        r#"{{"pack": "db", "version": 1, "program": {program:?},
 "facts": [
  {{"name": "db.rows", "stream": true, "type": {{"type": "string"}}, "effect": ["reads"],
    "params": {{"type": "object", "properties": {{"of": {{"type": "string"}}, "from": {{"type": "integer"}}}}, "required": ["of"]}}}},
  {{"name": "db.size", "type": {{"type": "integer"}}}}],
 "actions": [{{"name": "db.query", "main": "sql", "effect": ["reads"],
   "params": {{"type": "object", "required": ["sql"], "properties": {{"sql": {{"type": "string"}}}}}}}}]}}"#
    )
}

/// The first opening of a stream of a pack starts the program, and what the script asks before
/// the program has said its `hello` is held back. A stream that is left early is closed, and
/// one that ended by itself is not.
#[test]
fn a_script_goes_through_a_stream_of_a_pack() {
    let scratch = Scratch::new("rows");
    let steps = r#"sleep 0.1; hello; hear; hear; hear
say '{"kind": "element", "stream": 1, "gives": "a"}'; hear
say '{"kind": "element", "stream": 1, "gives": "b"}'; hear
say '{"kind": "no_more", "stream": 1}'; hear
say '{"kind": "done", "call": 1}'; hear; hear
say '{"kind": "element", "stream": 2, "gives": "c"}'; rest"#;
    scratch.file("db.json", &rows(steps));
    let asks = script(
        r#"  out.print "begins"
  for row in db.rows("all", from=2) { out.print row }
  db.query "between"
  for row in db.rows("first") take 1 { out.print row }
"#,
    );
    scratch.file("rows.cotl", &asks);
    let ran = cotl(&scratch, &["run", "--record", "made.jsonl", "rows.cotl"]);
    assert_eq!(
        (ran.status.code(), out(&ran).as_str(), err(&ran).as_str()),
        (Some(0), "begins\na\nb\nc\n", "")
    );
    assert_eq!(
        scratch.heard(),
        r#"started
{"kind": "watches", "watches": []}
{"kind": "open", "stream": 1, "fact": "db.rows", "with": {"of": "all", "from": 2}}
{"kind": "next", "stream": 1}
{"kind": "next", "stream": 1}
{"kind": "next", "stream": 1}
{"kind": "call", "call": 1, "do": "db.query", "with": {"sql": "between"}}
{"kind": "open", "stream": 2, "fact": "db.rows", "with": {"of": "first"}}
{"kind": "next", "stream": 2}
{"kind": "close", "stream": 2}
ended
"#
    );
    // What was written down is played again without the program.
    scratch.file("heard", "");
    let played = cotl(&scratch, &["run", "--replay", "made.jsonl", "rows.cotl"]);
    assert_eq!(played.status.code(), Some(0), "{}", err(&played));
    assert_eq!(out(&played), out(&ran));
    assert_eq!(scratch.heard(), "");

    // No program is started in a dry run: the stream is empty, or what is assumed for it.
    let dry = cotl(&scratch, &["run", "--dry-run", "rows.cotl"]);
    assert_eq!(dry.status.code(), Some(0), "{}", err(&dry));
    assert!(!out(&dry).contains("out.print \"a\""), "{}", out(&dry));
    let assume = "db.rows=[\"given\", \"more\"]";
    let dry = cotl(
        &scratch,
        &["run", "--dry-run", "--assume", assume, "rows.cotl"],
    );
    assert_eq!(out(&dry).matches("out.print \"given\"").count(), 2);
    assert_eq!(out(&dry).matches("out.print \"more\"").count(), 1);
    assert_eq!(scratch.heard(), "");

    // The effect of the use says what the pack says, and that it starts the program.
    let effects = cotl(&scratch, &["effects", "rows.cotl"]);
    let shown = out(&effects);
    let of = shown.lines().find(|line| line.contains("db.rows"));
    let of = of.unwrap_or_else(|| panic!("{shown}"));
    assert!(of.contains("starts") && of.contains("reads"), "{of}");
    let effects = cotl(&scratch, &["effects", "--json", "rows.cotl"]);
    let shown = out(&effects);
    let of = shown.lines().find(|line| line.contains("db.rows"));
    let of = of.unwrap_or_else(|| panic!("{shown}"));
    assert!(of.contains("\"program\": [\"sh\""), "{of}");

    // The program is of the run, and so is each of its streams.
    scratch.file(
        "apart.cotl",
        "place run pack \"db.json\"\n\naction all(of) {\n  for row in db.rows(of) { out.print row }\n}\n\naction main() {\n  all of each of in [\"a\"] parallel 2\n}\n",
    );
    let apart = cotl(&scratch, &["check", "apart.cotl"]);
    assert!(
        out(&apart).contains("apart.cotl:8:") && out(&apart).contains("error not_here: "),
        "{}",
        out(&apart)
    );
}

/// How a stream of such a pack fails, and what of its facts a script may read.
#[test]
fn a_stream_of_a_pack_fails_its_for() {
    let asks = script(
        r#"  for row in db.rows("x") { out.print row }
"#,
    );
    for (name, steps, printed, told) in [
        (
            "midway",
            r#"hello; hear; hear; hear
say '{"kind": "element", "stream": 1, "gives": "a"}'; hear
say '{"kind": "no_more", "stream": 1, "code": "busy", "message": "the table is locked"}'; rest"#,
            "a\n",
            "busy: the table is locked",
        ),
        (
            "kind",
            r#"hello; hear; hear; hear
say '{"kind": "element", "stream": 1, "gives": 7}'; rest"#,
            "",
            "bad_input: what `db.rows` gives takes a text, and this is an int",
        ),
        (
            "gone",
            r#"hello; hear; hear; hear
say '{"kind": "element", "stream": 1, "gives": "a"}'; exit 0"#,
            "a\n",
            "refused: the program of the pack `db`: ",
        ),
        (
            "no-hello",
            "exit 3",
            "",
            "refused: the program of the pack `db`: ",
        ),
    ] {
        let scratch = Scratch::new(&format!("rows-{name}"));
        scratch.file("db.json", &rows(steps));
        scratch.file("rows.cotl", &asks);
        let ran = cotl(&scratch, &["run", "rows.cotl"]);
        assert_eq!(
            (ran.status.code(), out(&ran).as_str()),
            (Some(1), printed),
            "{name}: {}",
            err(&ran)
        );
        let said = err(&ran);
        assert!(
            said.contains("rows.cotl:4") && said.contains(told),
            "{name}: {said}"
        );
        let is_closed = scratch
            .heard()
            .contains(r#"{"kind": "close", "stream": 1}"#);
        assert_eq!(is_closed, name == "kind", "{name}: {}", scratch.heard());
    }
    let scratch = Scratch::new("rows-size");
    scratch.file("db.json", &rows("hello; rest"));
    scratch.file("rows.cotl", &script("  out.print db.size\n"));
    let ran = cotl(&scratch, &["run", "rows.cotl"]);
    assert_eq!(ran.status.code(), Some(2));
    assert!(
        err(&ran).contains("a script takes the actions and the streams of a pack that comes from a program, and none of its other facts and its events"),
        "{}",
        err(&ran)
    );
}

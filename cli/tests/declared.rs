//! What the tool makes of the records that a file declares: `cotl describe` says them and
//! their JSON Schema, and a command line fills a parameter of one (RFC 0017, "The tool";
//! RFC 0018, "The command line").

use std::path::PathBuf;
use std::process::{Command, Output};

use cotl_core::{Limits, Value};

mod common;

use common::Starts;

/// A folder of one test, which is removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let folder =
            common::temp_dir().join(format!("cotl-declared-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("the folder is made");
        for (name, text) in files {
            std::fs::write(folder.join(name), text).expect("the file is written");
        }
        Self(folder)
    }

    fn cotl(&self, args: &[&str]) -> Output {
        let mut cotl: Command = common::command(env!("CARGO_BIN_EXE_cotl"));
        cotl.args(args).current_dir(&self.0).ended()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).expect("text")
}

const LIB: &str = "# How large a window is.\nrecord size { w: int = 80, h: int = 24 }\n";

const FILE: &str = r#"use "lib.cotl" as lib

# What a service says of a release.
record release {
  tag_name: text,
  # Not to be shown yet.
  #   Never on the front page.
  draft: bool = false,
  at: time = none,
  "content-type": "a" | "b" = none,
  took: duration = 3s,
  sum: bytes = x"00 ff",
  assets: [asset] = [],
  size: lib.size = {w: 3},
  # The one on the wall.
  wall: lib.size = {h: 9},
  more: any = none,
}
record asset { name: text, size: int }
record _own { a: int }

# Prints one.
action main(r: release, tags: [text] = ["a"], day: time = time.parse("2026-01-01T00:00:00Z"), wide: bool = false) {
  out.print json.text({tag: r.tag_name, at: r.at, took: r.took, sum: hex.encode(r.sum), assets: r.assets, tags: tags, size: r.size})
}
fn total(of: [asset]) = sum([a.size for a in of])
action say(what, size: lib.size = {h: 1}) { out.print what }
"#;

#[test]
fn describe_prints_the_records_of_a_file() {
    let folder = Scratch::new("describe", &[("lib.cotl", LIB), ("a.cotl", FILE)]);
    let told = folder.cotl(&["describe", "a.cotl"]);
    assert_eq!(told.status.code(), Some(0), "{}", text(&told.stderr));
    assert_eq!(
        text(&told.stdout),
        r#"a.cotl:4: record release
    What a service says of a release.
  tag_name: text
  draft: bool = false
    Not to be shown yet.
      Never on the front page.
  at: time = none
  content-type: "a" | "b" = none
  took: duration = 3s
  sum: bytes = x"00 ff"
  assets: [asset] = []
  size: lib.size = {w: 3}
  wall: lib.size = {h: 9}
    The one on the wall.
  more: any = none

a.cotl:19: record asset
  name: text
  size: int

a.cotl:23: action main(r: release, tags: [text] = ["a"], day: time = time.parse("2026-01-01T00:00:00Z"), wide: bool = false)
    Prints one.

a.cotl:26: fn total(of: [asset]) gives int or num

a.cotl:27: action say(what: text, size: lib.size = {h: 1})
"#
    );

    let told = folder.cotl(&["describe", "--json", "a.cotl"]);
    let lines: Vec<&str> = text(&told.stdout).lines().collect();
    assert_eq!(lines.len(), 6, "{lines:#?}");
    assert_eq!(
        lines[1],
        r#"{"kind": "record", "file": "a.cotl", "line": 19, "name": "asset", "fields": [{"name": "name", "optional": false, "type": "text", "description": ""}, {"name": "size", "optional": false, "type": "int", "description": ""}], "schema": {"type": "object", "properties": {"name": {"type": "string"}, "size": {"type": "integer"}}, "required": ["name", "size"]}, "description": ""}"#
    );
    assert!(
        lines[0].contains(
            r#"{"name": "draft", "optional": true, "type": "bool", "default": "false", "description": "Not to be shown yet.\n  Never on the front page."}"#
        ),
        "{}",
        lines[0]
    );
    let release = r#"{"type": "object", "description": "What a service says of a release.", "properties": {"tag_name": {"type": "string"}, "draft": {"type": "boolean", "description": "Not to be shown yet.\n  Never on the front page.", "default": false}, "at": {"type": ["string", "null"], "format": "date-time", "default": null}, "content-type": {"type": ["string", "null"], "enum": ["a", "b", null], "default": null}, "took": {"type": "number", "format": "duration", "default": 3}, "sum": {"type": "string", "contentEncoding": "base64", "default": "AP8="}, "assets": {"type": "array", "items": {"type": "object", "properties": {"name": {"type": "string"}, "size": {"type": "integer"}}, "required": ["name", "size"]}, "default": []}, "size": {"type": "object", "description": "How large a window is.", "properties": {"w": {"type": "integer", "default": 80}, "h": {"type": "integer", "default": 24}}, "default": {"w": 3, "h": 24}}, "wall": {"type": "object", "description": "The one on the wall.", "properties": {"w": {"type": "integer", "default": 80}, "h": {"type": "integer", "default": 24}}, "default": {"w": 80, "h": 9}}, "more": {"default": null}}, "required": ["tag_name"]}"#;
    assert!(
        lines[0].contains(&format!(r#""schema": {release}, "#)),
        "{}",
        lines[0]
    );
    // What the declaration names is written out in its place, and a value that is computed is
    // not in the schema.
    let main = format!(
        r#""gives": "none", "schema": {{"type": "object", "properties": {{"r": {release}, "tags": {{"type": "array", "items": {{"type": "string"}}, "default": ["a"]}}, "day": {{"type": "string", "format": "date-time"}}, "wide": {{"type": "boolean", "default": false}}}}, "required": ["r"], "additionalProperties": false}}, "#
    );
    assert!(lines[2].contains(&main), "{}", lines[2]);
    assert!(!lines[3].contains("schema"), "{}", lines[3]);
    // A parameter without a type is a text, and what is written after a `=` is read by its
    // type.
    let say = r#""schema": {"type": "object", "properties": {"what": {"type": "string"}, "size": {"type": "object", "description": "How large a window is.", "properties": {"w": {"type": "integer", "default": 80}, "h": {"type": "integer", "default": 24}}, "default": {"w": 80, "h": 1}}}, "required": ["what"], "additionalProperties": false}, "#;
    assert!(lines[4].contains(say), "{}", lines[4]);
    assert_eq!(
        lines[5],
        r#"{"kind": "summary", "files": 1, "actions": 2, "functions": 1, "records": 2, "lets": 0, "errors": 0}"#
    );
    // Each line is JSON.
    for line in lines {
        assert!(Value::from_json(line, Limits::default()).is_ok(), "{line}");
    }
}

#[test]
fn a_command_line_gives_a_declared_record_as_json() {
    let folder = Scratch::new("words", &[("lib.cotl", LIB), ("a.cotl", FILE)]);
    let json = r#"{"tag_name": "v1", "at": "2026-01-02T03:04:05Z", "took": 90, "sum": "AAE=", "assets": [{"name": "x", "size": 1, "id": 2}]}"#;
    let ran = folder.cotl(&["run", "a.cotl", json, "q", "r"]);
    assert_eq!(ran.status.code(), Some(0), "{}", text(&ran.stderr));
    assert_eq!(
        text(&ran.stdout),
        "{\"tag\": \"v1\", \"at\": \"2026-01-02T03:04:05Z\", \"took\": 90, \"sum\": \"0001\", \"assets\": [{\"name\": \"x\", \"size\": 1}], \"tags\": [\"q\", \"r\"], \"size\": {\"w\": 3, \"h\": 24}}\n"
    );
    // What does not fit is told with the usage, before anything runs.
    for (word, why) in [
        (
            r#"{"tag_name": 1}"#,
            "`r` of `main`: `tag_name` is an int, and takes a text",
        ),
        (
            r#"{"tag_name": "v", "assets": [{"name": "x"}]}"#,
            "`r` of `main`: `assets[0]` needs the field `size`",
        ),
        (
            r#"{"tag_name": "v", "sum": "!"}"#,
            "`r` of `main`: `sum` is a text, and takes bytes",
        ),
        (
            r#"{"tag_name": "v", "content-type": "c"}"#,
            "`r` of `main`: `[\"content-type\"]` is another text than \"a\" or \"b\"",
        ),
        ("[1]", "`[1]` is no record written as JSON, for `r`"),
    ] {
        let ran = folder.cotl(&["run", "a.cotl", word]);
        assert_eq!(ran.status.code(), Some(2), "{word}");
        let errors = text(&ran.stderr);
        assert_eq!(errors.lines().next(), Some(&*format!("a.cotl: {why}")));
        assert_eq!(
            errors.lines().nth(1),
            Some("usage: a.cotl R [TAGS …] [DAY] [--wide]")
        );
        assert!(ran.stdout.is_empty(), "{word}");
    }
}

/// A recording holds what the words were, and a replay reads it by the declaration again.
#[test]
fn a_run_with_a_declared_record_is_played_again() {
    let script = "record hook { url: text, at: time, key: bytes = x\"\" }\naction main(hooks: [hook], more: [int] = []) {\n  out.print json.text([{u: h.url, at: h.at, key: hex.encode(h.key)} for h in hooks])\n  out.print sum(more)\n}\n";
    let folder = Scratch::new("replay", &[("s.cotl", script)]);
    let words = [
        "run",
        "--record",
        "run.jsonl",
        "s.cotl",
        r#"{"url": "a", "at": "2026-01-02T03:04:05Z", "key": "/w=="}"#,
        "--more",
        "2",
        "--more=3",
    ];
    let ran = folder.cotl(&words);
    assert_eq!(ran.status.code(), Some(0), "{}", text(&ran.stderr));
    let printed = "[{\"u\": \"a\", \"at\": \"2026-01-02T03:04:05Z\", \"key\": \"ff\"}]\n5\n";
    assert_eq!(text(&ran.stdout), printed);
    let again = folder.cotl(&["run", "--replay", "run.jsonl", "s.cotl"]);
    assert_eq!(again.status.code(), Some(0), "{}", text(&again.stderr));
    assert_eq!(text(&again.stdout), printed);
    // A head that takes something else is told, and nothing is played.
    let changed = script
        .replace("more: [int] = []", "more: [text] = []")
        .replace("sum(more)", "len(more)");
    std::fs::write(folder.0.join("s.cotl"), changed).expect("the file is written");
    let refused = folder.cotl(&["run", "--replay", "run.jsonl", "s.cotl"]);
    assert_eq!(refused.status.code(), Some(2), "{}", text(&refused.stderr));
    assert!(
        text(&refused.stderr)
            .contains("the run was given `more` as a list, and `main` takes [text] there"),
        "{}",
        text(&refused.stderr)
    );
}

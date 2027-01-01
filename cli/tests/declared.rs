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
  "content-type": "a" | "b" = none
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
    // By the name of a list it is the same type, and is held to it in the same way.
    for (of, status) in [("int", 0), ("text", 2)] {
        let named = script
            .replace("more: [int] = []", "more: more = []")
            .replace("sum(more)", "len(more) + 3")
            + &format!("record more = [{of}]\n");
        std::fs::write(folder.0.join("s.cotl"), named).expect("the file is written");
        let again = folder.cotl(&["run", "--replay", "run.jsonl", "s.cotl"]);
        let said = text(&again.stderr);
        assert_eq!(again.status.code(), Some(status), "{said}");
        let refused = "the run was given `more` as a list, and `main` takes more there";
        assert_eq!(said.contains(refused), status == 2, "{said}");
    }
}

/// The value behind a `=` stands in a schema at each place that names its record. So a few
/// lines may say one of any size, and one that has too much is `null`, with those behind it.
#[test]
fn the_schemas_of_a_file_have_a_bound() {
    let forty = vec!["{}"; 40].join(", ");
    let level = |at: usize| format!("record l{at} {{ x: [l{}] = [{forty}] }}\n", at - 1);
    let long = "a".repeat(1_000);
    let file = format!(
        "record l0 {{ a: text = \"{long}\" }}\n{}{}record small {{ a: int }}\n{}{}record last {{ a: int }}\naction act(a: l3) {{ out.print 1 }}\nfn f() = 1\n",
        level(1),
        level(2),
        level(3),
        level(4)
    );
    let folder = Scratch::new("bound", &[("a.cotl", &file)]);
    let told = folder.cotl(&["describe", "--json", "a.cotl"]);
    assert_eq!(told.status.code(), Some(0), "{}", text(&told.stderr));
    let lines: Vec<&str> = text(&told.stdout).lines().collect();
    let has = |line: &&str| {
        let schema = line.find("\"schema\": ").map(|at| &line[at + 10..]);
        schema.map(|schema| !schema.starts_with("null"))
    };
    let some = Some(true);
    let none = Some(false);
    assert_eq!(
        lines.iter().map(has).collect::<Vec<_>>(),
        [some, some, some, some, none, none, none, none, None, None]
    );
    assert!(lines.iter().map(|line| line.len()).sum::<usize>() < 17 << 20);
    // A line whose schema is `null` is JSON all the same.
    assert!(
        Value::from_json(lines[4], Limits::default()).is_ok(),
        "{}",
        lines[4]
    );
}

/// What is one of several records is printed with their names, and its schema names what may
/// be read as each of them.
#[test]
fn describe_prints_one_of_several_records() {
    let lib = "record moved { kind: \"moved\", by: int }\n";
    let file = r#"use "lib.cotl" as lib
# It is there now.
record added { kind: "added", path: text }
record removed { path: text, kind: "removed" | "gone" }
# What a later service says.
record other {
  # Its name.
  kind: text,
}
# What became of a file.
record change = added | removed |
  lib.moved
record wide = added | removed | other
fn first(c: change, w: wide = none) = c.kind
"#;
    let folder = Scratch::new("several", &[("lib.cotl", lib), ("a.cotl", file)]);
    let told = folder.cotl(&["describe", "a.cotl"]);
    assert_eq!(told.status.code(), Some(0), "{}", text(&told.stderr));
    let shown = "\na.cotl:11: record change = added | removed | lib.moved\n    What became of a file.\n\na.cotl:13: record wide = added | removed | other\n\na.cotl:14: fn first(c: change, w: wide = none) gives text\n";
    let told = text(&told.stdout);
    assert!(told.ends_with(shown), "{told}");

    let told = folder.cotl(&["describe", "--json", "a.cotl"]);
    let lines: Vec<&str> = text(&told.stdout).lines().collect();
    let added = r#"{"type": "object", "description": "It is there now.", "properties": {"kind": {"type": "string", "enum": ["added"]}, "path": {"type": "string"}}, "required": ["kind", "path"]}"#;
    let removed = r#"{"type": "object", "properties": {"path": {"type": "string"}, "kind": {"type": "string", "enum": ["removed", "gone"]}}, "required": ["path", "kind"]}"#;
    let moved = r#"{"type": "object", "properties": {"kind": {"type": "string", "enum": ["moved"]}, "by": {"type": "integer"}}, "required": ["kind", "by"]}"#;
    assert_eq!(
        lines[3],
        format!(
            r#"{{"kind": "record", "file": "a.cotl", "line": 11, "name": "change", "fields": [], "one_of": ["added", "removed", "lib.moved"], "schema": {{"description": "What became of a file.", "oneOf": [{added}, {removed}, {moved}]}}, "description": "What became of a file."}}"#
        )
    );
    // The last takes what the others do not.
    let other = r#"{"type": "object", "description": "What a later service says.", "properties": {"kind": {"type": "string", "description": "Its name.", "not": {"enum": ["added", "removed", "gone"]}}}, "required": ["kind"]}"#;
    let wide = format!(r#""schema": {{"oneOf": [{added}, {removed}, {other}]}}, "#);
    assert!(lines[4].contains(&wide), "{}", lines[4]);
    // Only what is one of several has the names.
    let named = lines.iter().filter(|line| line.contains("one_of")).count();
    assert_eq!(named, 2, "{lines:#?}");
    // What is behind the one that takes the rest is never read, and is not in the schema.
    let folder = Scratch::new(
        "never",
        &[(
            "a.cotl",
            "record a { kind: \"a\" }\nrecord o { kind: text }\nrecord b { kind: \"b\" }\nrecord c = a | o | b\naction main(c: c = none) { stop }\n",
        )],
    );
    let told = folder.cotl(&["describe", "--json", "a.cotl"]);
    let lines: Vec<&str> = text(&told.stdout).lines().collect();
    let both = r#""oneOf": [{"type": "object", "properties": {"kind": {"type": "string", "enum": ["a"]}}, "required": ["kind"]}, {"type": "object", "properties": {"kind": {"type": "string", "not": {"enum": ["a"]}}}, "required": ["kind"]}"#;
    assert!(lines[3].contains(&format!("{both}]}}")), "{}", lines[3]);
    let or_none = format!(r#""c": {{{both}, {{"type": "null"}}], "default": null}}"#);
    assert!(lines[4].contains(&or_none), "{}", lines[4]);
}

/// A command line gives one of them as JSON, whose fields are read by the types of the record
/// that its tag names, and is told what it may be.
#[test]
fn a_command_line_gives_one_of_several_records() {
    let file = "record added { kind: \"added\", path: text, took: duration }\nrecord removed { kind: \"removed\" }\nrecord change = added | removed\naction main(c: change) { out.print json.text(added(c)) }\n";
    let folder = Scratch::new("one-of", &[("a.cotl", file)]);
    let told = folder.cotl(&[
        "run",
        "a.cotl",
        r#"{"kind": "added", "path": "a", "took": 1.5, "x": 1}"#,
    ]);
    assert_eq!(
        text(&told.stdout),
        "{\"kind\": \"added\", \"path\": \"a\", \"took\": 1.5}\n"
    );
    assert_eq!(told.status.code(), Some(0), "{}", text(&told.stderr));
    let told = folder.cotl(&["run", "a.cotl", r#"{"kind": "copied"}"#]);
    assert_eq!(told.status.code(), Some(2));
    let first = text(&told.stderr).lines().next();
    assert_eq!(
        first,
        Some("a.cotl: `c` of `main`: `kind` is \"copied\", and takes \"added\" or \"removed\"")
    );
}

/// A schema stands no deeper than a line which has it as a member can be read as JSON.
#[test]
fn a_schema_is_read_by_the_language_itself() {
    // Each record that is named stands two levels further in, and each list one: also that of
    // the kinds of what may be `none`, and that of the texts that a field may have.
    let kinds = [
        "int",
        "int = none",
        "[int]",
        "[int] = [1]",
        "record = {}",
        "\"x\" | \"y\"",
        "\"x\" | \"y\" = none",
        "either",
        "either = none",
        "[either]",
        "any_more",
        "[any_more]",
    ];
    let several = "record x { kind: \"x\" }\nrecord y { kind: \"y\" | \"z\" }\nrecord o { kind: text }\n\
                   record either = x | y\nrecord any_more = x | y | o\n";
    for kind in kinds {
        let mut file: String = (0..40)
            .map(|at| format!("record r{at} {{ a: r{} = none }}\n", at + 1))
            .collect();
        file.push_str(&format!("record r40 {{ a: {kind} }}\n{several}"));
        let folder = Scratch::new("deep", &[("a.cotl", &file)]);
        let told = folder.cotl(&["describe", "--json", "a.cotl"]);
        let lines: Vec<&str> = text(&told.stdout).lines().collect();
        for line in &lines {
            assert!(Value::from_json(line, Limits::default()).is_ok(), "{line}");
        }
        let without = |line: &&&str| line.contains("\"schema\": null");
        let deep = lines.iter().filter(without).count();
        assert!(deep > 0 && lines[..deep].iter().all(|line| without(&line)));
        // That of the record before it would not be read.
        let inner = lines[deep].split_once("\"schema\": ").expect("a schema").1;
        let inner = inner.strip_suffix(", \"description\": \"\"}");
        let inner = inner.expect("a line of a record");
        let more = format!("{{\"schema\": {{\"properties\": {{\"a\": {inner}}}}}}}");
        assert!(Value::from_json(&more, Limits::default()).is_err());
    }
}

/// A record of a used file may have the name of one of the file.
#[test]
fn a_record_of_the_file_is_told_of_by_its_own_fields() {
    let lib = "record size { w: int }\n";
    let file = "use \"lib.cotl\" as lib\nrecord size { h: lib.size }\naction size_of(s: size, t: lib.size) { out.print s.h.w + t.w }\nfn width(x) = lib.size(x).w\n";
    let folder = Scratch::new("same", &[("lib.cotl", lib), ("a.cotl", file)]);
    let told = folder.cotl(&["describe", "--json", "a.cotl"]);
    assert_eq!(told.status.code(), Some(0), "{}", text(&told.stderr));
    let of_lib =
        r#"{"type": "object", "properties": {"w": {"type": "integer"}}, "required": ["w"]}"#;
    let own =
        format!(r#"{{"type": "object", "properties": {{"h": {of_lib}}}, "required": ["h"]}}"#);
    let lines: Vec<&str> = text(&told.stdout).lines().collect();
    assert!(
        lines[0].contains(&format!("\"schema\": {own}")),
        "{}",
        lines[0]
    );
    let both = format!(r#""properties": {{"s": {own}, "t": {of_lib}}}"#);
    assert!(lines[1].contains(&both), "{}", lines[1]);
}

/// The name of a field that is no word stands in quotes, as the declaration has it, so each
/// field is one line.
#[test]
fn describe_writes_the_name_of_a_field_as_the_file_does() {
    let file = r#"record r { "a\"b": int, "new\nline": text = "x\ny", "": int = 1, "content-type": text, plain: int }
"#;
    let folder = Scratch::new("quotes", &[("a.cotl", file)]);
    let told = folder.cotl(&["describe", "a.cotl"]);
    let wanted = r#"a.cotl:1: record r
  "a\"b": int
  "new\nline": text = "x\ny"
  "": int = 1
  "content-type": text
  plain: int
"#;
    assert_eq!(text(&told.stdout), wanted);
}

/// A list that is read as a whole is printed with the type of its elements, and its schema is
/// that of an array.
#[test]
fn describe_prints_a_list_that_is_read_as_a_whole() {
    let lib = "record row = [int]\n";
    let file = r#"use "lib.cotl" as lib
record review { user: text, state: "open" | "closed" = "open" }
# What the service says of a change.
record reviews = [review]
record table = [lib.row]
record few = ["a" | "b"]
action show(all: reviews, t: table = [], f: few = none) { return len(all) }
"#;
    let folder = Scratch::new("lists", &[("lib.cotl", lib), ("a.cotl", file)]);
    let told = folder.cotl(&["describe", "a.cotl"]);
    assert_eq!(told.status.code(), Some(0), "{}", text(&told.stderr));
    let shown = "\na.cotl:4: record reviews = [review]\n    What the service says of a change.\n\na.cotl:5: record table = [lib.row]\n\na.cotl:6: record few = [\"a\" | \"b\"]\n\na.cotl:7: action show(all: reviews, t: table = [], f: few = none) gives int\n";
    let told = text(&told.stdout);
    assert!(told.ends_with(shown), "{told}");

    let told = folder.cotl(&["describe", "--json", "a.cotl"]);
    let lines: Vec<&str> = text(&told.stdout).lines().collect();
    let review = r#"{"type": "object", "properties": {"user": {"type": "string"}, "state": {"type": "string", "enum": ["open", "closed"], "default": "open"}}, "required": ["user"]}"#;
    let said = r#""description": "What the service says of a change.""#;
    assert_eq!(
        lines[1],
        format!(
            r#"{{"kind": "record", "file": "a.cotl", "line": 4, "name": "reviews", "fields": [], "list_of": "review", "schema": {{"type": "array", {said}, "items": {review}}}, {said}}}"#
        )
    );
    assert_eq!(
        lines[2],
        r#"{"kind": "record", "file": "a.cotl", "line": 5, "name": "table", "fields": [], "list_of": "lib.row", "schema": {"type": "array", "items": {"type": "array", "items": {"type": "integer"}}}, "description": ""}"#
    );
    let of_action = format!(
        r#""properties": {{"all": {{"type": "array", "items": {review}}}, "t": {{"type": "array", "items": {{"type": "array", "items": {{"type": "integer"}}}}, "default": []}}, "f": {{"type": ["array", "null"], "items": {{"type": "string", "enum": ["a", "b"]}}, "default": null}}}}, "required": ["all"], "additionalProperties": false"#
    );
    assert!(lines[4].contains(&of_action), "{}", lines[4]);
    // Only what is such a list has the type of its elements.
    let named = lines.iter().filter(|line| line.contains("list_of")).count();
    assert_eq!(named, 3, "{lines:#?}");
}

/// A command line gives such a list as it gives a `[TYPE]`: each word and each option is an
/// element.
#[test]
fn a_command_line_gives_a_list_that_is_read_as_a_whole() {
    let lib = "record states = [\"open\" | \"closed\"]\nrecord few = [int]\n";
    let file = r#"use "lib.cotl" as lib
record review { user: text, state: text = "open" }
record reviews = [review]
action main(all: reviews, state: lib.states = [], sizes: lib.few = []) {
  out.print json.text([all, state, sizes])
}
"#;
    let folder = Scratch::new("list-words", &[("lib.cotl", lib), ("a.cotl", file)]);
    let ran = |words: &[&str]| {
        let told = folder.cotl(&[&["run", "a.cotl"], words].concat());
        let first = |out: &[u8]| text(out).lines().next().map(str::to_owned);
        (
            told.status.code(),
            first(&told.stdout).or_else(|| first(&told.stderr)),
        )
    };
    let gives = |status: i32, line: &str| (Some(status), Some(line.to_owned()));
    assert_eq!(
        ran(&[
            r#"{"user": "a", "x": 1}"#,
            "--state=open",
            r#"{"user": "b"}"#,
            "--sizes",
            "1",
            "--state",
            "closed",
            "--sizes",
            "2"
        ]),
        gives(
            0,
            r#"[[{"user": "a", "state": "open"}, {"user": "b", "state": "open"}], ["open", "closed"], [1, 2]]"#
        )
    );
    assert_eq!(
        ran(&["3"]),
        gives(2, "a.cotl: `3` is no record written as JSON, for `all`")
    );
    assert_eq!(
        ran(&[r#"{"user": 3}"#]),
        gives(
            2,
            "a.cotl: `all` of `main`: `[0].user` is an int, and takes a text"
        )
    );
    assert_eq!(
        ran(&[r#"{"user": "a"}"#, "--state", "gone"]),
        gives(
            2,
            r#"a.cotl: `gone` is none of "open" | "closed", for `state`"#
        )
    );
    assert_eq!(ran(&[]), gives(2, "a.cotl: `all` is not given"));
    assert_eq!(
        ran(&["--help"]),
        gives(0, "usage: a.cotl ALL … [STATE …] [SIZES …]")
    );
    // No word is a list, by whatever name.
    let of_lists = "record row = [int]\nrecord table = [row]\naction main(t: table) { stop }\n";
    let folder = Scratch::new("list-of-lists", &[("a.cotl", of_lists)]);
    let told = folder.cotl(&["check", "a.cotl"]);
    let wanted = "a.cotl:3:13: error unfit_head: no command line can start `main`: `t` is of type `table`, and no word is a list\n";
    assert!(
        text(&told.stdout).starts_with(wanted),
        "{}",
        text(&told.stdout)
    );
}

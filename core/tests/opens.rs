//! The elements of written commands that begin with a value from outside the file
//! ([`Loaded::open_elements`]): a parameter of an action that the file gives, and a
//! fact that the host names.

use cotl_core::{Files, Host, Loaded, OpenElement, Outside, Pack, Place, UseError, Used, load};

/// A pack with three actions that take a command, each in one of the ways that a
/// call writes one, and with facts of which the tests name two as values from
/// outside.
const DESK: &str = r#"{
  "pack": "desk",
  "facts": [
    {"name": "front.selection", "type": {"type": "string"}},
    {"name": "front.var.file", "type": {"type": "string"}},
    {"name": "front.folder", "type": {"type": "string"}},
    {"name": "clock.now", "type": {"type": "string"}}
  ],
  "actions": [
    {"name": "tab.new",
     "params": {"type": "object", "properties": {
       "command": {"type": "array", "items": {"type": "string"}}, "folder": {"type": "string"}}}},
    {"name": "proc.run", "main": "command",
     "params": {"type": "object", "properties": {
       "command": {"type": "array", "items": {"type": "string"}}}, "required": ["command"]}},
    {"name": "proc.pipe",
     "params": {"type": "object", "properties": {
       "pipe": {"type": "array", "items": {"type": "array", "items": {"type": "string"}}}},
       "required": ["pipe"]}},
    {"name": "notify", "main": "text",
     "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}
  ],
  "events": [
    {"name": "file.changed",
     "fields": {"type": "object", "properties": {"path": {"type": "string"}}}}
  ]
}"#;

/// A file beside the one that is loaded, which gives an action with two parameters:
/// the second begins an element of its command.
const LIB: &str = r#"action show(quiet, ref) {
  let always = "HEAD"
  tab.new command=["git", "show", ref, always]
}

let branch = "main"
"#;

struct OneFile;

impl Files for OneFile {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        if path == "lib.cotl" {
            return Ok(Used {
                name: "lib.cotl".to_owned(),
                text: LIB.to_owned(),
            });
        }
        Err(format!("no file `{path}`").into())
    }
}

fn loaded(source: &str) -> Loaded {
    let place = r#"{"place": "run", "level": 3, "packs": ["desk"]}"#;
    let packs = vec![Pack::from_json(DESK).expect("the pack")];
    let host = Host::new(Place::from_json(place).expect("the place"), packs).expect("the host");
    load("opens.cotl", source, &host, &mut OneFile)
        .unwrap_or_else(|findings| panic!("{source}\n{findings:#?}"))
}

/// Text that a program gave, as a host of a desk names it.
fn gave(fact: &str) -> bool {
    fact == "front.selection" || fact.starts_with("front.var.")
}

/// The elements that were found, each as `LINE:COLUMN VALUE`: where it begins, and
/// the value from outside, a parameter as `ACTION(PARAM)`.
fn said(found: &[OpenElement]) -> Vec<String> {
    let said = found.iter().map(|element| {
        let with = match &element.begins_with {
            Outside::Param { action, param } => format!("{action}({param})"),
            Outside::Fact(fact) => fact.clone(),
            other => panic!("another begin than the two: {other:?}"),
        };
        let (start, end) = (element.start, element.end);
        assert!(start < end, "{element:?}");
        format!("{}:{} {with}", start.line, start.column)
    });
    said.collect()
}

/// The elements of a file.
fn opens(source: &str) -> Vec<String> {
    said(&loaded(source).open_elements(source, &gave))
}

#[test]
fn an_element_that_is_a_parameter_is_listed_in_each_way_of_writing_a_command() {
    let source = r#"action log(what) {
  tab.new command=["git", "log", what]
  proc.run ["git", "show", what]
  proc.pipe pipe=[["git", "log", what], ["head", what]]
}
"#;
    assert_eq!(
        opens(source),
        [
            "2:34 log(what)",
            "3:28 log(what)",
            "4:34 log(what)",
            "4:50 log(what)",
        ]
    );
}

#[test]
fn an_element_that_begins_with_a_parameter_is_listed_and_one_that_holds_it_later_is_not() {
    let source = r#"action log(what, dir) {
  tab.new command=["git", "log", f"{what}.bak"]
  tab.new command=["git", "log", f"{dir}{what}"]
  tab.new command=["git", "log", f"--format={what}"]
  tab.new command=["git", "log", f"./{what}"]
  tab.new command=["git", "log", "HEAD"] folder=what
}
"#;
    assert_eq!(opens(source), ["2:34 log(what)", "3:34 log(dir)"]);
}

#[test]
fn what_stands_after_two_dashes_or_behind_the_code_of_a_shell_is_no_option() {
    let source = r#"action log(what, code) {
  tab.new command=["git", "log", "--", what]
  tab.new command=["git", "log", what, "--", what]
  tab.new command=["sh", "-c", "git log \"$1\"", "sh", what]
  tab.new command=["sh", "-c", code, "sh", what]
  tab.new command=[what, "--version"]
}
"#;
    // The program itself is not judged, and the code of a shell is an element that
    // the shell may read as an option.
    assert_eq!(opens(source), ["3:34 log(what)", "5:32 log(code)"]);
}

#[test]
fn an_element_of_a_list_of_words_is_from_outside_as_one_of_any_list() {
    let source = r#"action log(files: words = [], n: int = 1) {
  tab.new command=["nvim", files[0]]
  tab.new command=["nvim", text(n)]
}
"#;
    assert_eq!(opens(source), ["2:28 log(files)"]);
}

#[test]
fn a_name_that_takes_its_value_from_a_parameter_is_followed() {
    let source = r#"action log(what, files: list, opts: record) {
  let ref = what ?? "HEAD"
  let shown = if ref == "" then "HEAD" else ref
  tab.new command=["git", "log", shown]
  let last = "HEAD"
  tab.new command=["git", "log", last]
  set last = f"{what}^"
  tab.new command=["git", "show", last]
  for file in files {
    tab.new command=["nvim", file]
  }
  tab.new command=["nvim", name] each name in files
  tab.new command=["nvim", files[0], opts.file]
  defer {
    proc.run ["rm", what] else {
      proc.run ["rm", "-f", what]
    }
  }
}
"#;
    // A `set` counts wherever it stands: the name `last` has the value from then on,
    // and the text is not followed in the order of a run.
    assert_eq!(
        opens(source),
        [
            "4:34 log(what)",
            "6:34 log(what)",
            "8:35 log(what)",
            "10:30 log(files)",
            "12:28 log(files)",
            "13:28 log(files)",
            "13:38 log(opts)",
            "15:21 log(what)",
            "16:29 log(what)",
        ]
    );
    // An element ends where its value does: after the `]` of a key, and with the
    // name of a field.
    let found = loaded(source).open_elements(source, &gave);
    let ends = found[5..7].iter().map(|element| element.end.column);
    assert_eq!(ends.collect::<Vec<_>>(), [36, 47]);
}

#[test]
fn the_one_or_the_other_of_a_choice_and_the_halves_of_a_sum_are_followed() {
    let source = r#"action log(what, other, dir) {
  tab.new command=["git", "log", what or "HEAD"]
  tab.new command=["git", "log", "HEAD" or what]
  tab.new command=["git", "log", other and what]
  tab.new command=["git", "log", what and "HEAD"]
  tab.new command=["git", "log", what + ".bak"]
  tab.new command=["git", "log", "./" + what]
  tab.new command=["git", "log", "" + what]
  tab.new command=["git", "log", f"./{dir}" + what]
  tab.new command=["git", "log", f"{dir}" + what]
  tab.new command=["git", "log", "./" + dir + what]
  let own = ""
  tab.new command=["git", "log", f"{own}" + what]
  tab.new command=["git", "log", if what != "" then what else "HEAD"]
  tab.new command=["git", "log", f"{own}{what}"]
  tab.new command=["git", "log", own + "./" + what]
  tab.new command=["git", "log", own + (own + what) + "x"]
  tab.new command=["git", "log", own + ("./" + own) + what]
}
"#;
    // The first of `and` is given only where it is empty. A sum begins with its
    // second half where the first may be empty, and never where the first begins
    // with a text that the file writes.
    assert_eq!(
        opens(source),
        [
            "2:34 log(what)",
            "3:34 log(what)",
            "4:34 log(what)",
            "6:34 log(what)",
            "8:34 log(what)",
            "10:34 log(dir)",
            "13:34 log(what)",
            "14:34 log(what)",
            "15:34 log(what)",
            "17:34 log(what)",
        ]
    );
}

#[test]
fn the_steps_of_an_if_are_gone_into_and_a_name_is_told_with_the_first_that_reaches_it() {
    let source = r#"action log(first, second) {
  if first != "" {
    tab.new command=["git", "log", first]
  } else if second != "" {
    tab.new command=["git", "show", second]
  } else {
    tab.new command=["git", "diff", first]
  }
  let both = second ?? first
  let either = first ?? second
  tab.new command=["git", "log", both, either]
}
"#;
    // A name that two parameters reach is told with the one that stands first in
    // the head, in whatever order the two are written where the name takes them.
    assert_eq!(
        opens(source),
        [
            "3:36 log(first)",
            "5:37 log(second)",
            "7:37 log(first)",
            "11:34 log(first)",
            "11:40 log(first)",
        ]
    );
}

#[test]
fn a_let_of_the_file_and_one_at_the_head_of_a_value_and_what_is_written_are_followed() {
    let source = r#"let picked = front.selection
let shown = picked ?? "HEAD"
let plain = "HEAD"

action open(what) {
  tab.new command=["nvim", shown, plain]
  tab.new command=["nvim", (let a = what; a)]
  tab.new command=["nvim", (let a = what; "x")]
  let both = [what, "HEAD"]
  tab.new command=["git", "log", both[1]]
  let named = {ref: what, depth: 1}
  tab.new command=["git", "log", named.ref]
  let fixed = ["HEAD", {ref: "main"}]
  tab.new command=["git", "log", fixed[0]]
}
"#;
    // No item of a list is told apart from the others: a list that has one value
    // from outside has it at each place.
    assert_eq!(
        opens(source),
        [
            "6:28 front.selection",
            "7:28 open(what)",
            "10:34 open(what)",
            "12:34 open(what)",
        ]
    );
}

#[test]
fn what_is_added_to_a_name_counts_unless_its_let_begins_with_a_written_text() {
    let source = r#"action log(what) {
  let args = "--grep="
  set args += what
  tab.new command=["git", "log", args]
  let rest = ""
  set rest += what
  tab.new command=["git", "log", rest]
  let more = ["HEAD"]
  set more += [what]
  tab.new command=["git", "log", more[1]]
  let since = f"--since={what}"
  if what != "" {
    set since += what
  }
  tab.new command=["git", "log", since]
  let grep = "--grep=" + rest
  set grep += what
  tab.new command=["git", "log", grep]
}
"#;
    assert_eq!(opens(source), ["7:34 log(what)", "10:34 log(what)"]);
}

#[test]
fn an_action_of_the_file_that_is_given_a_parameter_is_followed() {
    let source = r#"action log(what) {
  _show what
  _show "HEAD" range=what
  _quiet "HEAD"
}

action _show(ref, range = "") {
  _run ref
  tab.new command=["git", "log", range]
}

action _run(ref) {
  tab.new command=["git", "show", ref]
}

action _quiet(ref) {
  tab.new command=["git", "show", "-q", ref]
}
"#;
    // What the file itself gives `_quiet` is written, and no caller's.
    assert_eq!(opens(source), ["9:34 log(what)", "13:35 log(what)"]);
}

#[test]
fn a_parameter_of_an_action_of_the_file_takes_what_its_type_lets_begin_an_option() {
    let source = r#"action log(what: record) {
  _count what.n
  _show what.ref
  _loud what.loud
}

action _count(n: int) {
  tab.new command=["head", "-n", f"{n}"]
}

action _show(ref: text) {
  tab.new command=["git", "show", ref]
}

action _loud(loud: bool) {
  tab.new command=["git", "show", f"{loud}"]
}
"#;
    assert_eq!(opens(source), ["12:35 log(what)"]);
}

#[test]
fn a_parameter_whose_type_begins_no_option_is_none_from_outside() {
    let source = r#"action view(loud: bool, way: "tall" | "wide", flag: "-v" | "-q", n: int, x: num) {
  tab.new command=["view", f"{loud}", way, flag, f"{n}", f"{x}"]
}
"#;
    // A number below zero begins with `-`, and no `"--"` mends a program that
    // takes it for more than a number: it is not told.
    assert_eq!(opens(source), ["2:44 view(flag)"]);
}

#[test]
fn a_fact_that_the_host_names_is_a_value_from_outside_and_the_time_is_none() {
    let source = r#"action open() {
  tab.new command=["nvim", front.selection]
  tab.new command=["nvim", front.var.file, front.folder, clock.now]
  let picked = front.selection
  tab.new command=["nvim", f"{picked}.bak"]
  tab.new command=["touch", f"{clock.now}.log"]
}

action _inner(text) {
  tab.new command=["nvim", text]
}
"#;
    assert_eq!(
        opens(source),
        [
            "2:28 front.selection",
            "3:28 front.var.file",
            "5:28 front.selection",
        ]
    );
}

#[test]
fn a_long_chain_of_names_is_followed_to_its_end() {
    // Each name takes its value from the one before, and the command stands last:
    // the names are reached one after the other, each once. The bound on the time
    // holds a reading that goes through the chain once for each name, and tells
    // no more than that.
    let count = 20_000;
    let mut source = String::from("action log(what) {\n  let n0 = what\n");
    for at in 1..count {
        source.push_str(&format!("  let n{at} = n{} ?? \"\"\n", at - 1));
    }
    source.push_str(&format!(
        "  tab.new command=[\"git\", \"log\", n{}]\n}}\n",
        count - 1
    ));
    let began = std::time::Instant::now();
    let found = opens(&source);
    assert_eq!(found, [format!("{}:34 log(what)", count + 2)]);
    assert!(began.elapsed() < std::time::Duration::from_secs(20));
}

#[test]
fn a_long_sum_is_gone_down_once() {
    // A sum of many values is a row of sums, each the first half of the next: a
    // reading that goes down the row anew at each of them takes the square of
    // its length. The file is a third of the most that a file may be.
    let count = 150_000;
    let mut source = String::from("action log(what) {\n  let o = \"\"\n  let all = o");
    for _ in 0..count {
        source.push_str("+o");
    }
    source.push_str("+what\n  tab.new command=[\"git\", \"log\", all]\n}\n");
    let began = std::time::Instant::now();
    assert_eq!(opens(&source), ["4:34 log(what)"]);
    assert!(began.elapsed() < std::time::Duration::from_secs(20));
}

#[test]
fn no_more_elements_are_listed_than_a_file_has_warnings() {
    // The place of an element is counted from the start of its line: a line with
    // very many of them is not counted once for each.
    let count = 30_000;
    let mut source = String::from("action log(what) {\n  tab.new command=[\"git\"");
    for _ in 0..count {
        source.push_str(", what");
    }
    source.push_str("]\n}\n");
    let began = std::time::Instant::now();
    let found = opens(&source);
    assert_eq!(found.len(), 100);
    assert_eq!(found[0], "2:27 log(what)");
    assert_eq!(found[99], format!("2:{} log(what)", 27 + 99 * 6));
    assert!(began.elapsed() < std::time::Duration::from_secs(20));
}

#[test]
fn a_file_that_is_used_is_not_gone_into_and_its_names_are_not_taken_for_the_file_s_own() {
    // The action of the file that is used has the same number among its file's
    // actions as `log` has here, and its second name is `ref` there and `kept`
    // here: what `log` gives it reaches no name of this file. So it is with the
    // first `let` of the two files: the one here is the selection, and the one
    // there is a text of that file.
    let source = r#"use "lib.cotl" as lib

let picked = front.selection

action log(what) {
  let kept = "HEAD"
  lib.show "q" ref=what
  tab.new command=["git", "log", kept, lib.branch]
  notify picked
}
"#;
    assert_eq!(opens(source), [] as [&str; 0]);
    // The file that is used is asked for itself, by its number among those that
    // the file uses, with its own text.
    let file = loaded(source);
    assert_eq!(file.used_files().collect::<Vec<_>>(), ["lib.cotl"]);
    let of_used = file.open_elements_of_used(0, LIB, &gave);
    assert_eq!(said(&of_used), ["3:35 show(ref)"]);
    assert_eq!(file.open_elements_of_used(1, LIB, &gave), []);
}

#[test]
fn the_event_of_a_rule_is_no_parameter_of_an_action_that_the_file_gives() {
    let source = r#"on file.changed {
  proc.run ["fmt", event.path]
}

action tidy(path) {
  proc.run ["fmt", path]
}
"#;
    assert_eq!(opens(source), ["6:20 tidy(path)"]);
}

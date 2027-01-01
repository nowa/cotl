//! A pattern that a `let` of a file names, and a parameter that takes any value, from the
//! text of a file to what its run prints.

mod common;

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

use common::Starts;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let at = common::temp_dir().join(format!("cotl-named-{}-{name}", std::process::id()));
        fs::create_dir(&at).expect("a folder of its own");
        Self(at)
    }

    fn file(&self, name: &str, text: &str) {
        fs::write(self.0.join(name), text).expect("a file");
    }

    fn cotl(&self, words: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_cotl"))
            .args(words)
            .current_dir(&self.0)
            .ended()
    }

    /// What `cotl check` says of a text, without the name of the file.
    fn found(&self, text: &str) -> Vec<String> {
        self.file("checked.cotl", text);
        let ended = self.cotl(&["check", "checked.cotl"]);
        let said = String::from_utf8(ended.stdout).expect("text");
        let of_file = said
            .lines()
            .filter_map(|line| line.strip_prefix("checked.cotl:"));
        of_file.map(str::to_owned).collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn out(ended: &Output) -> String {
    let (said, wrong) = (&ended.stdout, &ended.stderr);
    assert!(wrong.is_empty(), "{}", String::from_utf8_lossy(wrong));
    String::from_utf8(said.clone()).expect("text")
}

const LIB: &str = "let tag = re\"^v(\\d+)\\.(\\d+)$\"\nlet _own = re\"x\"\nlet most = 3\n";

#[test]
fn a_pattern_has_a_name_in_its_file_and_in_those_that_use_it() {
    let folder = Folder::new("runs");
    folder.file("lib.cotl", LIB);
    folder.file(
        "main.cotl",
        r##"use "lib.cotl" as lib

fn is_word(t) = t matches word

action main(t) {
  out.print f"{t matches word} {is_word("ab")} {t matches lib.tag} {lib.most}"
  out.print re.replace(t, word, "-")
  out.print len(re.all(t, word))
  if t matches lib.tag { out.print join(re.find(t, lib.tag).groups, " ") }
  for word in ["v*", "x*"] { out.print t matches word }
  out.print len([t for word in ["v1.2"] where t matches word])
}

let word = re"[a-z]+"

example is_word("12") gives false
example "v1.2" matches lib.tag gives true
"##,
    );
    assert_eq!(out(&folder.cotl(&["check", "main.cotl"])), "ok: 1 file\n");
    assert_eq!(
        out(&folder.cotl(&["run", "main.cotl", "v1.2"])),
        "true true true 3\n-1.2\n1\n1 2\ntrue\nfalse\n1\n"
    );
    // The name of a pattern is told as one, and is among what the file gives.
    let said = out(&folder.cotl(&["describe", "lib.cotl"]));
    assert!(
        said.contains("lib.cotl:1: let tag gives pattern\n"),
        "{said}"
    );
    assert!(said.contains("lib.cotl:3: let most gives int\n"), "{said}");
    assert!(!said.contains("_own"), "{said}");
}

#[test]
fn a_pattern_is_no_value_under_its_name_either() {
    let folder = Folder::new("refused");
    folder.file("lib.cotl", LIB);
    let no_value = |name: &str| {
        format!(
            "`{name}` names a pattern, and a pattern is no value: it stands on the right of `matches`, and as an argument of `re.find`, `re.all`, `re.places` and `re.replace`"
        )
    };
    for (line, at, name) in [
        ("out.print word", 13, "word"),
        ("out.print [word]", 14, "word"),
        ("out.print word.text", 13, "word"),
        ("out.print word matches word", 13, "word"),
        ("let other = word", 15, "word"),
        ("out.print split(t, word)", 22, "word"),
        ("out.print lib.tag", 13, "lib.tag"),
    ] {
        let text = format!(
            "use \"lib.cotl\" as lib\nlet word = re\"[a-z]+\"\naction main(t) {{\n  {line}\n}}\n"
        );
        let found = folder.found(&text);
        assert_eq!(
            found,
            [format!("4:{at}: error syntax: {}", no_value(name))],
            "{line}"
        );
    }
    let of = |line: &str| {
        let text = format!("let word = re\"[a-z]+\"\naction main(t) {{\n  {line}\n}}\n");
        folder.found(&text).join("\n")
    };
    // A `let` of the steps names none, and none is changed.
    assert!(of("let p = re\"x\"").starts_with("3:11: error syntax: a pattern is no value: "));
    assert!(
        of("set word = \"a\"").contains("`word` names a pattern, and `set` does not change it")
    );
    // What stands in the place of one, and is none.
    let none = of("out.print re.find(t, t)");
    assert!(
        none.contains("`pattern` of `re.find` is a pattern, and this is none"),
        "{none}"
    );
    // One that is no pattern is told where it is written, and once.
    let text = "let word = re\"[a-z\"\naction main(t) {\n  out.print t matches word\n  out.print re.find(t, word)\n}\n";
    let found = folder.found(text);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("1:"), "{found:?}");
    // The file's own name is not taken from it, and a name that is near one is told.
    let found =
        folder.found("use \"lib.cotl\" as lib\naction main(t) { out.print t matches lib._own }\n");
    assert!(
        found[0].contains("`_own` is the own name of the file"),
        "{found:?}"
    );
    let found =
        folder.found("use \"lib.cotl\" as lib\naction main(t) { out.print t matches lib.tga }\n");
    assert!(found[0].contains("gives no `tga`"), "{found:?}");
}

#[test]
fn a_parameter_of_any_type_takes_every_value() {
    let folder = Folder::new("any");
    folder.file(
        "main.cotl",
        "action _say(what: any, how: any = none) {\n  out.print json.text([kind(what), how])\n}\n\
         fn same(x: any) = x\n\
         action main() {\n  _say 3\n  _say [1, \"a\"]\n  _say none how={a: 1}\n  _say same(5s)\n}\n",
    );
    assert_eq!(
        out(&folder.cotl(&["run", "main.cotl"])),
        "[\"int\", null]\n[\"list\", null]\n[\"none\", {\"a\": 1}]\n[\"duration\", null]\n"
    );
    let found = folder.found("action say(what: any) { out.print what }\naction main() { say 1 }\n");
    assert_eq!(
        found,
        [
            "1:18: error syntax: `any` is no type of a parameter of `say`, which is called from outside this file"
        ]
    );
    // A `??` after one may be taken, and one without a type is a text as before.
    assert_eq!(
        folder.found("action _a(x: any) { out.print x ?? 1 }\naction main() { _a 1 }\n"),
        [""; 0]
    );
    let found = folder.found("action _a(x) { out.print x }\naction main() { _a 1 }\n");
    assert!(
        found[0]
            .contains("`x` is a text, since the head names no type for it, and is given an int"),
        "{found:?}"
    );
}

/// How many places there must be is told where it is written, or where its kind is known.
#[test]
fn a_number_of_places_below_one_is_told_and_left_as_it_is() {
    let folder = Folder::new("exactly");
    let found = |exactly: &str| {
        let calls = ["replace(t, \"a\", ", "re.replace(t, re\"a\", "].map(|call| {
            let text = format!("fn f(t) = {call}\"b\", exactly={exactly})\n");
            folder.file("places.cotl", &text);
            folder.cotl(&["check", "--fix", "places.cotl"]);
            let now = fs::read_to_string(folder.0.join("places.cotl")).expect("the file");
            assert_eq!(now, text, "no fix for {exactly}");
            let found = folder.found(&text);
            let message = |one: &String| one.split_once(": ").expect("a place").1.to_owned();
            found.iter().map(message).collect::<Vec<_>>()
        });
        let of_a_text = |one: &String| one.replace("`re.replace`", "`replace`");
        assert_eq!(
            calls[0],
            calls[1].iter().map(of_a_text).collect::<Vec<_>>(),
            "{exactly}"
        );
        calls[0].clone()
    };
    for exactly in ["1", "12", "none", "len(t)", "t.places"] {
        assert_eq!(found(exactly), [""; 0], "{exactly}");
    }
    for exactly in ["0", "-1"] {
        let told = format!("error bad_arguments: `exactly` is 1 or more, and this is {exactly}");
        assert_eq!(found(exactly), [told]);
    }
    // The hint names what says it for each of the two.
    let both = "fn a(t) = replace(t, \"a\", \"b\", exactly=0)\n\
                fn b(t) = re.replace(t, re\"a\", \"b\", exactly=0)\n";
    folder.file("places.cotl", both);
    let said = folder.cotl(&["check", "places.cotl"]).stdout;
    let said = String::from_utf8(said).expect("text");
    for hint in ["`old in t` says", "`re.all(t, pattern)` gives"] {
        assert_eq!(said.matches(hint).count(), 1, "{said}");
    }
    for (exactly, kind) in [("\"1\"", "text"), ("1.0", "num"), ("upper(t)", "text")] {
        let told = format!(
            "error bad_arguments: `exactly` of `replace` takes an int, and this is a {kind}"
        );
        assert_eq!(found(exactly), [told]);
    }
}

#[test]
fn one_part_is_mended_into_two_and_none_is_told_alone() {
    let folder = Folder::new("parts");
    let text = |most: &str| format!("fn cut(t) = split(t, \"=\", max={most})\n");
    // The 1 of Python, which counts the cuts, has one meaning here.
    for (written, after) in [("1", "2"), ("0", "0"), ("-1", "-1"), ("2", "2")] {
        folder.file("parts.cotl", &text(written));
        folder.cotl(&["check", "--fix", "parts.cotl"]);
        let now = fs::read_to_string(folder.0.join("parts.cotl")).expect("the file");
        assert_eq!(now, text(after), "{written}");
        let found = folder.found(&text(written));
        assert_eq!(found.len(), usize::from(written != "2"), "{found:?}");
        for one in found {
            let says = "error bad_arguments: `max` counts the parts and not the cuts, so it is from 2, and this is ";
            assert!(one.contains(&format!("{says}{written}")), "{one}");
        }
    }
}

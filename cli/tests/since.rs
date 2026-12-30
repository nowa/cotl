//! `cotl effects --since LIST FILE` (RFC 0017, "A list that was approved"): what differs
//! between the list of a file and one that was kept.

mod common;

use std::path::PathBuf;
use std::process::{Command, Output};

use common::Starts;

fn out(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("the output is UTF-8")
}

fn err(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("the errors are UTF-8")
}

/// A folder of this test alone, which is removed when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = common::temp_dir().join(format!("cotl-since-{}-{name}", std::process::id()));
        std::fs::create_dir(&path).expect("the folder is new");
        Self(path)
    }

    fn file(&self, name: &str, text: &str) {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().expect("it is in a folder")).expect("it is made");
        std::fs::write(path, text).expect("the file is written");
    }

    /// The tool, started in the folder.
    fn cotl(&self, arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_cotl"))
            .args(arguments)
            .current_dir(&self.0)
            .ended()
    }

    /// Keeps the list of a file under a name.
    fn keep(&self, list: &str, arguments: &[&str]) {
        let kept = self.cotl(&[&["effects", "--json"], arguments].concat());
        assert_eq!(kept.status.code(), Some(0), "{}{}", out(&kept), err(&kept));
        std::fs::write(self.0.join(list), &kept.stdout).expect("the list is written");
    }

    /// What is said of `new` since the list of `old`, both texts of the file `it.cotl`,
    /// with the status.
    fn since(&self, old: &str, new: &str) -> (i32, String) {
        self.file("it.cotl", old);
        self.keep("list", &["it.cotl"]);
        self.file("it.cotl", new);
        let said = self.cotl(&["effects", "--since", "list", "it.cotl"]);
        assert_eq!(err(&said), "");
        (said.status.code().unwrap_or(-1), out(&said))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const DEPLOY: &str = r#"#!/usr/bin/env -S cotl run
# Builds the site and puts it on a server.
action main(server, dry: bool = false) {
  proc.read ["git", "status", "--porcelain"] as changes
  if changes != "" { fail "commit the changes first" }
  proc.run ["make", "build"]
  proc.run ["rsync", "-a", "--delete"] + (if dry then ["--dry-run"] else []) + ["public/", f"{server}:/srv/site/"]
    retry 2 wait 10s
  out.print f"the site is on {server}"
}
"#;

#[test]
fn a_copy_to_another_server_is_shown() {
    let folder = Folder::new("server");
    let new = DEPLOY
        .replace(
            "  proc.run [\"rsync\"",
            "  let to = env(\"DEPLOY_HOST\") ?? server\n  proc.run [\"rsync\"",
        )
        .replace("{server}:/srv", "{to}:/srv");
    let (status, said) = folder.since(DEPLOY, &new);
    let rsync = r#"proc.run ["rsync", "-a", "--delete"] + … + ["public/", f"{…}:/srv/site/"]"#;
    assert_eq!(
        said,
        format!(
            "- it.cotl:7: starts: {rsync}; in main; at most 3\n    \
                 command from the argument server\n    \
                 command by the argument dry\n    \
                 by the answer of proc.read (line 4), the answer of proc.run (line 7)\n\
             + it.cotl:7: reads: env(\"DEPLOY_HOST\"); in main; at most 1\n    \
                 by the answer of proc.read (line 4)\n\
             + it.cotl:8: starts: {rsync}; in main; at most 3\n    \
                 command from env(\"DEPLOY_HOST\"), the argument server\n    \
                 command by the argument dry\n    \
                 by the answer of proc.read (line 4), the answer of proc.run (line 8)\n\
             + it.cotl:3: fails: main\n    \
                 by env(\"DEPLOY_HOST\")\n\
             2 added, 1 gone, 0 with other answers, 3 the same; other text: it.cotl\n"
        )
    );
    assert_eq!(status, 1);
}

#[test]
fn the_same_file_is_the_same_wherever_it_lies() {
    let folder = Folder::new("lies");
    let used = "action write(path: text) {\n  file.write path text=\"x\"\n}\n";
    let of = "use \"../lib/it.cotl\" as lib\n\naction main(a: text) {\n  lib.write a\n}\n";
    folder.file("one/bin/it.cotl", of);
    folder.file("one/lib/it.cotl", used);
    folder.keep("list", &["one/bin/it.cotl"]);
    folder.file("two/deep/bin/other.cotl", of);
    folder.file("two/deep/lib/it.cotl", used);
    let said = folder.cotl(&["effects", "--since", "list", "two/deep/bin/other.cotl"]);
    assert_eq!(
        out(&said),
        "0 added, 0 gone, 0 with other answers, 1 the same\n"
    );
    assert_eq!(said.status.code(), Some(0));

    // A text that is another is named by its name, also where the list is the same.
    folder.file("two/deep/lib/it.cotl", &format!("# more\n{used}"));
    let said = folder.cotl(&["effects", "--since", "list", "two/deep/bin/other.cotl"]);
    let lines = out(&said);
    let lines: Vec<&str> = lines.lines().collect();
    assert_eq!(
        lines[0],
        "the list is the same, and the text is not: a condition, a number or the order of the \
         steps may be another"
    );
    let whole = folder.0.canonicalize().expect("the folder is there");
    assert_eq!(
        lines[1],
        format!(
            "0 added, 0 gone, 0 with other answers, 1 the same; other text: {}",
            whole.join("two/deep/lib/it.cotl").display()
        )
    );
    assert_eq!(lines.len(), 2);
    assert_eq!(said.status.code(), Some(1));
}

/// The lines of a comparison but the last, and the last without the texts.
fn parts(said: &str) -> (Vec<&str>, &str) {
    let mut lines: Vec<&str> = said.lines().collect();
    let last = lines.pop().unwrap_or_default();
    (lines, last.split("; other text").next().unwrap_or_default())
}

const NOTE: &str = "the list is the same, and the text is not: a condition, a number or the \
                    order of the steps may be another";

#[test]
fn a_line_that_moves_changes_nothing() {
    let folder = Folder::new("moves");
    let of = "action main() {\n  let home = env(\"HOME\")\n  let twice = env(\"HOME\")\n  \
              proc.read [\"git\", home ?? \"\"] as a\n  out.print a + (twice ?? \"\")\n}\n";
    let (status, said) = folder.since(of, &format!("# One more line.\n\n{of}"));
    assert_eq!(
        parts(&said),
        (
            vec![NOTE],
            "0 added, 0 gone, 0 with other answers, 4 the same"
        )
    );
    assert_eq!(status, 1);
    let (status, said) = folder.since(of, of);
    assert_eq!(said, "0 added, 0 gone, 0 with other answers, 4 the same\n");
    assert_eq!(status, 0);
}

#[test]
fn an_answer_of_another_use_is_shown() {
    let folder = Folder::new("answer");
    let of = |which: &str| {
        format!(
            "action main(safe: text, wild: text) {{\n  proc.read [safe] as a\n  \
             proc.read [wild] as b\n  proc.run [\"sh\", \"-c\", {which}]\n}}\n"
        )
    };
    let (status, said) = folder.since(&of("a"), &of("b"));
    assert_eq!(
        parts(&said),
        (
            vec![
                "~ it.cotl:4: starts: proc.run [\"sh\", \"-c\", …]; in main; at most 1",
                "    command from the answer of proc.read (line 3)",
            ],
            "0 added, 0 gone, 1 with other answers, 2 the same"
        )
    );
    assert_eq!(status, 1);

    // The two differ by what their own commands are computed from, one step before.
    let of = |which: &str| {
        format!(
            "action main() {{\n  proc.read [\"git\", \"log\"] as g\n  \
             proc.read [\"curl\", \"x\"] as c\n  proc.read [g] as a\n  proc.read [c] as b\n  \
             proc.run [\"sh\", \"-c\", {which}]\n}}\n"
        )
    };
    let (_, said) = folder.since(&of("a"), &of("b"));
    assert_eq!(
        parts(&said),
        (
            vec![
                "~ it.cotl:6: starts: proc.run [\"sh\", \"-c\", …]; in main; at most 1",
                "    command from the answer of proc.read (line 5)",
            ],
            "0 added, 0 gone, 1 with other answers, 4 the same"
        )
    );

    // Of two uses that are written the same, the first of the one list is held to the first
    // of the other.
    let of = |first: &str, second: &str| {
        format!(
            "action main() {{\n  proc.read [\"a\"] as a\n  proc.read [\"b\"] as b\n  \
             proc.read [\"c\"] as c\n  proc.read [\"d\"] as d\n  \
             file.write a text={first}\n  file.write c text={second}\n}}\n"
        )
    };
    let (_, said) = folder.since(&of("b", "d"), &of("d", "b"));
    assert_eq!(
        parts(&said),
        (
            vec![
                "~ it.cotl:6: writes: file.write … text=…; in main; at most 1",
                "    text from the answer of proc.read (line 5)",
                "~ it.cotl:7: writes: file.write … text=…; in main; at most 1",
                "    text from the answer of proc.read (line 3)",
            ],
            "0 added, 0 gone, 2 with other answers, 4 the same"
        )
    );

    // So it is where the two stand on one line.
    let of = |which: &str| {
        format!(
            "action main() {{\n  proc.read [\"date\"] as a; proc.read [\"curl\", \"x\"] as b\n  \
             proc.run [\"sh\", \"-c\", {which}]\n}}\n"
        )
    };
    let (_, said) = folder.since(&of("a"), &of("b"));
    assert_eq!(
        parts(&said),
        (
            vec![
                "~ it.cotl:3: starts: proc.run [\"sh\", \"-c\", …]; in main; at most 1",
                "    command from the answer of proc.read (line 2)",
            ],
            "0 added, 0 gone, 1 with other answers, 2 the same"
        )
    );
}

#[test]
fn a_fact_that_is_written_otherwise_is_another_source() {
    let folder = Folder::new("fact");
    let of = |name: &str| {
        format!("action main() {{\n  let a = env(\"{name}\") ?? \"\"\n  proc.run [\"sh\", a]\n}}\n")
    };
    // The two lines of the use do not read alike, so both are printed.
    let (_, said) = folder.since(&of("HOME"), &of("CMD"));
    assert_eq!(
        parts(&said),
        (
            vec![
                "- it.cotl:2: reads: env(\"HOME\"); in main; at most 1",
                "- it.cotl:3: starts: proc.run [\"sh\", …]; in main; at most 1",
                "    command from env(\"HOME\")",
                "+ it.cotl:2: reads: env(\"CMD\"); in main; at most 1",
                "+ it.cotl:3: starts: proc.run [\"sh\", …]; in main; at most 1",
                "    command from env(\"CMD\")",
                "- it.cotl:1: fails: main",
                "    by env(\"HOME\")",
                "+ it.cotl:1: fails: main",
                "    by env(\"CMD\")",
            ],
            "2 added, 2 gone, 0 with other answers, 0 the same"
        )
    );
}

#[test]
fn a_loop_whose_uses_decide_about_one_another_is_the_same() {
    let folder = Folder::new("loop");
    let of = "action main(dir: text) {\n  let n = dir\n  while n != \"\" {\n    \
              proc.read [\"next\", n] as m\n    set n = m\n  }\n  out.print n\n}\n";
    let (_, said) = folder.since(of, &format!("\n{of}"));
    assert_eq!(
        parts(&said),
        (
            vec![NOTE],
            "0 added, 0 gone, 0 with other answers, 2 the same"
        )
    );
    let (_, said) = folder.since(of, &of.replace("\"next\"", "\"other\""));
    // The use itself is another, and so is what comes from it.
    assert_eq!(
        parts(&said).1,
        "1 added, 1 gone, 1 with other answers, 0 the same"
    );
}

#[test]
fn what_makes_an_action_fail_is_compared() {
    let folder = Folder::new("fails");
    let of = |first: &str, second: &str| {
        format!(
            "action main() {{\n  proc.read [\"a\"]{first} as a\n  proc.read [\"b\"]{second} as b\n  \
             out.print \"x\"\n}}\n"
        )
    };
    // Which of the two ends the run changes, and what the run does then, too.
    let (status, said) = folder.since(&of(" ok=[0, 1]", ""), &of("", " ok=[0, 1]"));
    assert_eq!(status, 1);
    let (_, last) = parts(&said);
    assert!(!last.starts_with("0 added, 0 gone, 0 with"), "{said}");

    // A use may be the same, and only what comes of its failure another.
    let of = |otherwise: &str| {
        format!("action main() {{\n  proc.run [\"a\"]{otherwise}\n  out.print \"x\"\n}}\n")
    };
    let (status, said) = folder.since(&of(" else pass"), &of(""));
    assert_eq!(
        (status, parts(&said)),
        (
            1,
            (
                vec![
                    "+ it.cotl:1: fails: main",
                    "    by the answer of proc.run (line 2)",
                ],
                "0 added, 0 gone, 0 with other answers, 2 the same"
            )
        )
    );

    // A step that computes what may fail is of no use of the list.
    let of = |least: &str| {
        format!("action main(n: int, m: int) {{\n  out.print \"x\"\n  let a = 1 / {least}\n}}\n")
    };
    let (status, said) = folder.since(&of("n"), &of("m"));
    assert_eq!(
        parts(&said),
        (
            vec![
                "- it.cotl:1: fails: main",
                "    by the argument n",
                "+ it.cotl:1: fails: main",
                "    by the argument m",
            ],
            "0 added, 0 gone, 0 with other answers, 1 the same"
        )
    );
    assert_eq!(status, 1);
}

/// A use that is put off as well stands twice in a list, at one place.
#[test]
fn two_uses_at_one_place_are_two() {
    let folder = Folder::new("twice");
    let of = |first: &str| {
        format!(
            "action _stops() {{\n  proc.run [\"a\"]\n}}\naction main() {{{first}\n  _stops\n}}\n"
        )
    };
    let (status, said) = folder.since(&of("\n  defer { _stops }"), &of(""));
    assert_eq!(status, 1);
    assert_eq!(
        parts(&said),
        (
            vec![
                "- it.cotl:2: starts: proc.run [\"a\"]; in main; at most 1; deferred",
                "+ it.cotl:4: fails: main",
                "    by the answer of proc.run (line 2)",
            ],
            "0 added, 1 gone, 0 with other answers, 1 the same"
        )
    );
}

#[test]
fn a_kept_value_is_known_by_its_name_and_its_file() {
    let folder = Folder::new("kept");
    let of =
        "keep seen = 0\n\non pushed {\n  file.write \"log\" text=f\"{seen}\"\n  set seen += 1\n}\n";
    folder.file("serve.cotl", of);
    let place = ["--place", "serve", "--lines", "pushed", "serve.cotl"];
    folder.keep("list", &place);
    folder.file("serve.cotl", &format!("# more\n{of}"));
    let since = [&["effects", "--since", "list"], &place[..]].concat();
    let said = out(&folder.cotl(&since));
    assert_eq!(parts(&said).0, [NOTE], "{said}");
    folder.file("serve.cotl", &of.replace("seen", "met"));
    let said = out(&folder.cotl(&since));
    assert_eq!(
        parts(&said).1,
        "1 added, 1 gone, 0 with other answers, 0 the same",
        "{said}"
    );
}

#[test]
fn two_kept_values_of_one_name_are_told_apart_by_their_files() {
    let folder = Folder::new("files");
    let lib = "keep seen = 0\n\naction note() {\n  file.write \"log\" text=f\"{seen}\"\n  \
               set seen += 1\n}\n";
    folder.file("lib.cotl", lib);
    let of = |step: &str| {
        format!(
            "use \"lib.cotl\" as lib\n\nkeep seen = 0\n\non pushed {{\n  {step}\n  \
             set seen += 1\n}}\n"
        )
    };
    let place = ["--place", "serve", "--lines", "pushed", "serve.cotl"];
    folder.file("serve.cotl", &of("lib.note"));
    folder.keep("list", &place);
    folder.file("serve.cotl", &of("file.write \"log\" text=f\"{seen}\""));
    let said = out(&folder.cotl(&[&["effects", "--since", "list"], &place[..]].concat()));
    let last = parts(&said).1;
    assert_eq!(
        last, "1 added, 1 gone, 0 with other answers, 0 the same",
        "{said}"
    );
}

/// A script with every kind of argument, of source and of use.
const MANY: &str = r#"use "lib.cotl" as lib

# What is written whole, and what is in part.
action main(a: text, many: list, dry: bool = false) {
  proc.run ["x", a] within=5m ok=[0, 2]
  proc.run ["y"] within=90s folder="d"
  proc.run ["slow"] within=1500ms
  proc.run ["slow"] within=200ms
  let home = env("HOME"); let other = env("HOME")
  file.write path.join(home ?? "/", "q") text=f"z{a}-{other ?? "none"}"
  file.write "with a \"quote\"\n" text='its {x}'
  lib.give a
  proc.run ["env"] env={PATH: "/usr/bin", TOKEN: env("TOKEN") ?? ""}
  proc.run ["tail"] + many + ["-", a] input="one\ntwo"
  for name in many take 7 {
    proc.read ["git", "log", name] retry 2 wait 1s as log
    if log != "" { out.print trim(log); out.print {b: 1, a: 2.5, c: [none, true, a]} }
  }
  defer { file.remove "with a \"quote\"\n" }
  if dry { out.print file.exists(a) }
}

action second() { proc.read ["date"] as a; proc.read ["date", a] as b; out.print a + b }
"#;

#[test]
fn a_use_is_printed_as_in_the_list_of_its_file() {
    let folder = Folder::new("printed");
    let lib = "action give(of: text) {\n  proc.run [\"a\", \"b\"] within=5s\n  \
               file.write \"log\" text=of\n}\n";
    folder.file("lib.cotl", lib);
    folder.file("many.cotl", MANY);
    folder.file("none.cotl", "action main() {\n  let a = 1\n}\n");
    let list = folder.cotl(&["effects", "many.cotl"]);
    assert_eq!(list.status.code(), Some(0), "{}", out(&list));
    let list = out(&list);
    assert!(list.lines().count() > 30, "{list}");
    for (of, now, mark) in [
        ("none.cotl", "many.cotl", '+'),
        ("many.cotl", "none.cotl", '-'),
    ] {
        folder.keep("list", &[of]);
        let said = out(&folder.cotl(&["effects", "--since", "list", now]));
        // Without the lines of failures, which the list for a person does not have.
        let mut uses = String::new();
        let mut is_use = false;
        for line in parts(&said).0 {
            if let Some(line) = line.strip_prefix(&format!("{mark} ")) {
                is_use = !line.contains(": fails: ");
                if is_use {
                    uses.push_str(line);
                    uses.push('\n');
                }
            } else if is_use {
                uses.push_str(&line[2..]);
                uses.push('\n');
            }
        }
        assert_eq!(uses, list, "{now}");
    }
}

#[test]
fn the_comparison_is_written_as_json_too() {
    let folder = Folder::new("json");
    folder.file("lib.cotl", "action give() {\n  out.print \"x\"\n}\n");
    folder.file(
        "it.cotl",
        "use \"lib.cotl\" as lib\naction main() {\n  proc.run [\"a\"]\n  lib.give\n}\n",
    );
    folder.keep("list", &["it.cotl"]);
    let list = std::fs::read_to_string(folder.0.join("list")).expect("the list is there");
    let lines: Vec<&str> = list.lines().collect();
    let whole = folder.0.canonicalize().expect("the folder is there");
    assert!(
        lines[0].starts_with(r#"{"kind": "file", "file": "it.cotl", "role": "named", "sha256": ""#),
        "{list}"
    );
    let used = whole.join("lib.cotl");
    let used = format!(
        r#"{{"kind": "file", "file": "{}", "path": "lib.cotl", "role": "used", "sha256": ""#,
        used.display()
    );
    assert!(lines[1].starts_with(&used), "{list}");
    assert!(
        lines[2].starts_with(
            r#"{"kind": "effect", "file": "it.cotl", "line": 3, "column": 3, "in": "main""#
        ),
        "{list}"
    );

    folder.file("it.cotl", "action main() {\n  proc.run [\"b\"]\n}\n");
    let said = folder.cotl(&["effects", "--since=list", "--json", "it.cotl"]);
    assert_eq!(said.status.code(), Some(1));
    let said = out(&said);
    let since: Vec<(String, String)> = said
        .lines()
        .map(|line| {
            let of = |name: &str| {
                let (_, value) = line
                    .split_once(&format!("\"{name}\": \""))
                    .unwrap_or_default();
                value.split('"').next().unwrap_or_default().to_owned()
            };
            (of("kind"), of("since"))
        })
        .collect();
    let since: Vec<(&str, &str)> = since.iter().map(|(a, b)| (&**a, &**b)).collect();
    assert_eq!(
        since,
        [
            ("file", "other"),
            ("file", "gone"),
            ("effect", "gone"),
            ("effect", "gone"),
            ("effect", "added"),
            ("summary", "")
        ],
        "{said}"
    );
    // What was gone is written as it was kept.
    let gone = lines[2].strip_suffix('}').unwrap_or_default();
    assert!(
        said.contains(&format!("{gone}, \"since\": \"gone\"}}\n")),
        "{said}"
    );
    assert!(
        said.ends_with(
            "{\"kind\": \"summary\", \"files\": 1, \"added\": 1, \"gone\": 2, \"other\": 0, \
             \"same\": 0, \"texts\": 2, \"errors\": 0}\n"
        ),
        "{said}"
    );
}

#[test]
fn the_files_of_a_place_and_of_packs_are_texts_of_the_list() {
    let folder = Folder::new("place");
    let pack = |more: &str| {
        format!(
            r#"{{"pack": "db", "version": 1, "program": ["./db"], "actions": [{{"name":
                "db.close", "description": "Closes.{more}", "effect": ["writes"]}}]}}"#
        )
    };
    folder.file("db.json", &pack(""));
    folder.file(
        "it.cotl",
        "place run pack \"db.json\"\naction main() {\n  db.close\n}\n",
    );
    folder.keep("list", &["it.cotl"]);
    folder.file("db.json", &pack(" It says more."));
    let said = folder.cotl(&["effects", "--since", "list", "it.cotl"]);
    let said = out(&said);
    assert_eq!(parts(&said).0, [NOTE], "{said}");
    assert!(
        said.ends_with("1 the same; other text: db.json\n"),
        "{said}"
    );

    // The file of a place is one, whatever it is called.
    let place = r#"{"place": "out", "level": 3, "packs": ["out"]}"#;
    folder.file("one.json", place);
    folder.file("two.json", place);
    folder.file("say.cotl", "action main() {\n  out.print \"1\"\n}\n");
    folder.keep("list", &["--place", "one.json", "say.cotl"]);
    let since = |place: &str| {
        let words = ["effects", "--since", "list", "--place", place, "say.cotl"];
        out(&folder.cotl(&words))
    };
    assert_eq!(
        since("two.json"),
        "0 added, 0 gone, 0 with other answers, 1 the same\n"
    );
    folder.file("two.json", &place.replace("{", "{ "));
    let said = since("two.json");
    assert!(said.ends_with("; other text: two.json\n"), "{said}");
    // A place that the tool carries is no file.
    let said = since("run");
    assert!(said.ends_with("; other text: one.json\n"), "{said}");
}

/// A list from a version that words its sources otherwise says the same as it did.
#[test]
fn the_words_of_a_source_are_not_compared() {
    let folder = Folder::new("words");
    folder.file(
        "it.cotl",
        "action main(who: text) {\n  proc.read [\"git\", who] as a\n  \
         proc.read [\"curl\", env(\"HOST\") ?? \"\"] as b\n  proc.run [\"sh\", a + b]\n}\n",
    );
    folder.keep("list", &["it.cotl"]);
    let list = std::fs::read_to_string(folder.0.join("list")).expect("the list is there");
    let since = |list: &str| {
        folder.file("other", list);
        let given = folder.cotl(&["effects", "--since", "other", "it.cotl"]);
        (given.status.code(), out(&given))
    };
    let same = "0 added, 0 gone, 0 with other answers, 4 the same\n";
    let otherwise = list
        .replace("the answer of ", "what comes of ")
        .replace("the argument ", "argument ");
    assert_ne!(otherwise, list);
    assert_eq!(since(&otherwise), (Some(0), same.to_owned()));
    // What a source is of is compared.
    for (one, other) in [
        ("\"name\": \"who\"", "\"name\": \"whom\""),
        ("\"kind\": \"argument\"", "\"kind\": \"event\""),
        (
            "\"said\": \"env(\\\"HOST\\\")\"",
            "\"said\": \"env(\\\"HOME\\\")\"",
        ),
    ] {
        let otherwise = list.replace(one, other);
        assert_ne!(otherwise, list, "{one}");
        assert_eq!(since(&otherwise).0, Some(1), "{one}");
    }
    // A source without its name is none.
    let less = list
        .replace("\"name\": \"who\", ", "")
        .replace(", \"name\": \"who\"", "");
    assert_ne!(less, list);
    folder.file("less", &less);
    let refused = folder.cotl(&["effects", "--since", "less", "it.cotl"]);
    assert_eq!(refused.status.code(), Some(2));
    assert!(
        err(&refused).contains("its `name` is no text"),
        "{}",
        err(&refused)
    );
}

#[test]
fn what_is_no_list_of_one_file_is_refused() {
    let folder = Folder::new("refused");
    folder.file("it.cotl", "action main() {\n  out.print \"1\"\n}\n");
    folder.file("bad.cotl", "action main() {\n  out.prin \"1\"\n}\n");
    folder.keep("list", &["it.cotl"]);
    let list = std::fs::read_to_string(folder.0.join("list")).expect("the list is there");
    let lines: Vec<&str> = list.lines().collect();
    let two = folder.cotl(&["effects", "--json", "it.cotl", "it.cotl"]);
    let bad = folder.cotl(&["effects", "--json", "bad.cotl"]);
    let less = |without: usize| {
        let mut lines = lines.clone();
        lines.remove(without);
        lines.join("\n")
    };
    let since = folder.cotl(&["effects", "--json", "--since", "list", "it.cotl"]);
    for (text, why) in [
        (String::new(), "it does not end with a `summary`"),
        ("it.cotl:2: prints".to_owned(), "line 1: "),
        ("[1]".to_owned(), "line 1: it is no object"),
        (out(&two), "of more than one file"),
        (out(&bad), "line 1: a list has no object `finding`"),
        (out(&since), "its `effects` is no whole number"),
        (less(0), "before 0.1.0-alpha.42"),
        (less(1), "is not the count of the uses before it"),
        (less(lines.len() - 1), "it does not end with a `summary`"),
        (format!("{list}{list}"), "it stands behind the `summary`"),
        (
            list.replace("\"column\": 3, ", ""),
            "its `column` is no whole number",
        ),
    ] {
        folder.file("wrong", &text);
        let said = folder.cotl(&["effects", "--since", "wrong", "it.cotl"]);
        assert_eq!(said.status.code(), Some(2), "{text}");
        assert_eq!(out(&said), "", "{text}");
        assert!(err(&said).contains(why), "{why}: {}", err(&said));
        assert!(
            err(&said).starts_with("cotl effects: wrong: "),
            "{}",
            err(&said)
        );
    }
    // A wrong use, a list that is not there, and a file that has no list.
    for wrong in [
        &["effects", "--since", "list", "it.cotl", "it.cotl"][..],
        &["effects", "--since", "list"],
        &["effects", "it.cotl", "--since"],
        &["effects", "--since", "a", "--since", "b", "it.cotl"],
        &["effects", "--since", "nowhere", "it.cotl"],
        &["effects", "--since", "list", "bad.cotl"],
    ] {
        assert_eq!(folder.cotl(wrong).status.code(), Some(2), "{wrong:?}");
    }
    let bad = folder.cotl(&["effects", "--json", "--since", "list", "bad.cotl"]);
    assert_eq!(bad.status.code(), Some(2));
    assert!(
        out(&bad)
            .ends_with("{\"kind\": \"summary\", \"files\": 1, \"effects\": 0, \"errors\": 1}\n"),
        "{}",
        out(&bad)
    );
}

#[test]
fn a_list_of_other_options_is_said_to_be_one() {
    let folder = Folder::new("options");
    folder.file("it.cotl", "action main() {\n  out.print \"1\"\n}\n");
    folder.keep("list", &["it.cotl"]);
    let list = std::fs::read_to_string(folder.0.join("list")).expect("the list is there");
    // As another version of the tool would have it, with one more thing to say.
    folder.file(
        "list",
        &list.replace("\"times\": 1", "\"times\": 1, \"more\": true"),
    );
    let said = folder.cotl(&["effects", "--since", "list", "it.cotl"]);
    assert_eq!(said.status.code(), Some(1));
    let said = out(&said);
    let (lines, last) = parts(&said);
    assert_eq!(
        lines.last(),
        Some(
            &"every text is the same, and the list is not: it was made by another version of \
              cotl, or with other options"
        ),
        "{said}"
    );
    assert_eq!(last, "1 added, 1 gone, 0 with other answers, 0 the same");
}

/// Bytes are marked in a list, so that a text which reads the same is another argument, and
/// so is a record that a file writes as the mark is written.
#[test]
fn bytes_in_a_list_are_bytes() {
    let folder = Folder::new("bytes");
    let pack = r#"{"pack": "cam", "actions": [{"name": "cam.show", "main": "it", "effect": ["writes"],
      "params": {"type": "object", "properties": {"it": {}}}}]}"#;
    folder.file("cam.json", pack);
    let of = |it: &str| format!("action main() {{\n  cam.show {it}\n}}\n");
    let list = |it: &str| {
        folder.file("it.cotl", &of(it));
        let said = folder.cotl(&["effects", "--json", "--pack", "cam.json", "it.cotl"]);
        assert_eq!(said.status.code(), Some(0), "{}", err(&said));
        out(&said)
    };
    assert!(list("x\"00 ff\"").contains(r#""with": {"it": {"$bytes": "AP8="}}"#));
    assert!(
        list("{\"$bytes\": \"AP8=\"}")
            .contains(r#""with": {"it": {"$record": [["$bytes", "AP8="]]}}"#)
    );
    std::fs::write(folder.0.join("list"), list("x\"00 ff\"")).expect("written");
    for (it, status) in [
        ("x\"00 ff\"", 0),
        ("\"AP8=\"", 1),
        ("{\"$bytes\": \"AP8=\"}", 1),
    ] {
        folder.file("it.cotl", &of(it));
        let words = [
            "effects", "--since", "list", "--pack", "cam.json", "it.cotl",
        ];
        let said = folder.cotl(&words);
        assert_eq!(
            said.status.code(),
            Some(status),
            "{it}: {}{}",
            out(&said),
            err(&said)
        );
    }
}

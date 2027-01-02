//! A file that says its place (RFC 0017, "The language: a file that says its place"):
//! how the tool and its two hosts read the first line of a file, and what they do
//! where the line and the command line do not say the same.

use std::path::PathBuf;
use std::process::{Command, Output};

mod common;

use common::Starts;

/// A folder of one test, which is removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let folder = common::temp_dir().join(format!("cotl-place-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("rules")).expect("the folder is made");
        Self(folder)
    }

    fn file(&self, name: &str, text: &str) -> String {
        let path = self.0.join(name);
        std::fs::write(&path, text).expect("the file is written");
        path.to_str().expect("a path of UTF-8").to_owned()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The tool with its words, to its end. It has no environment but the path on which
/// a source finds its shell.
fn cotl(words: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cotl"))
        .args(words)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .ended()
}

fn out(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn err(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// The pack of a source that knocks.
const DOOR: &str = r#"{"pack": "door", "version": 1, "events": [{"name": "knock"}]}"#;
/// A pack of another source.
const BELL: &str = r#"{"pack": "bell", "version": 1, "events": [{"name": "ring"}]}"#;
/// Rules for the first, without a line of their place.
const RULES: &str = "keep knocks = 0\non knock {\n  set knocks += 1\n}\n";
/// A place that has less than `run`: it starts no program.
const QUIET: &str = r#"{"place": "quiet", "level": 3, "packs": ["out", "file"]}"#;

/// The findings of a check, each as `LINE:COLUMN CODE MESSAGE`, without the name of
/// the file.
fn found(output: &Output) -> Vec<String> {
    out(output)
        .lines()
        .filter(|line| line.contains(": error ") || line.contains(": warning "))
        .map(|line| {
            let (at, rest) = line.split_once(": ").expect("a place");
            let at: Vec<&str> = at.rsplitn(3, ':').collect();
            let rest = rest
                .trim_start_matches("error ")
                .trim_start_matches("warning ");
            format!("{}:{} {}", at[1], at[0], rest.replacen(": ", " ", 1))
        })
        .collect()
}

#[test]
fn check_reads_each_file_at_the_place_that_it_says() {
    let scratch = Scratch::new("check");
    scratch.file("door.json", DOOR);
    let plain = scratch.file("rules/plain.cotl", RULES);
    let rules = scratch.file(
        "rules/door.cotl",
        &format!("# The door.\nplace serve pack \"../door.json\"\n{RULES}"),
    );
    let lines = scratch.file(
        "rules/lines.cotl",
        "place serve lines knock\non knock {\n  out.print event.line\n}\n",
    );
    let script = scratch.file(
        "script.cotl",
        "#!/usr/bin/env -S cotl run\nplace run\naction main() {\n  proc.run [\"true\"]\n}\n",
    );
    scratch.file("quiet.json", QUIET);
    let quiet = scratch.file(
        "quiet.cotl",
        "place \"quiet.json\"\naction main() {\n  out.print \"here\"\n}\n",
    );

    // Without the line, a file of rules is read at `run`, where its rules are none.
    let at_run = cotl(&["check", &plain]);
    assert_eq!(at_run.status.code(), Some(1));
    assert!(
        found(&at_run)[0].starts_with("1:1 not_here the place `run` does not keep"),
        "{:?}",
        found(&at_run)
    );
    // With it, nothing is named on the command line, and files of several places
    // are read by one command.
    let all = cotl(&["check", &rules, &lines, &script, &quiet]);
    assert_eq!(out(&all), "ok: 4 files\n", "{}", err(&all));
    assert_eq!(all.status.code(), Some(0));
    // The command line may say the same, by another path to the same file, and may
    // say what the line leaves out.
    let door = scratch.file("door.json", DOOR);
    let same = cotl(&["check", &rules, "--place", "serve", "--pack", &door]);
    assert_eq!(out(&same), "ok: 1 file\n", "{}", err(&same));
    let bare = scratch.file("rules/bare.cotl", &format!("place serve\n{RULES}"));
    let added = cotl(&["check", &bare, "--pack", &door]);
    assert_eq!(out(&added), "ok: 1 file\n", "{}", err(&added));
    // A file without the line is read where the command line says, beside one with it.
    let both = cotl(&["check", &plain, &rules, "--place", "serve", "--pack", &door]);
    assert_eq!(out(&both), "ok: 2 files\n", "{}", err(&both));

    // The place of a file is held: the script may not start a program there.
    let narrow = scratch.file(
        "narrow.cotl",
        "place \"quiet.json\"\naction main() {\n  proc.run [\"true\"]\n}\n",
    );
    let held = cotl(&["check", &narrow]);
    assert_eq!(
        found(&held),
        ["3:3 not_here the place `quiet` does not mount the action `proc.run`"]
    );
}

#[test]
fn a_line_that_says_otherwise_than_the_command_line_is_not_read() {
    let scratch = Scratch::new("otherwise");
    let door = scratch.file("door.json", DOOR);
    let bell = scratch.file("bell.json", BELL);
    let quiet = scratch.file("quiet.json", QUIET);
    let rules = scratch.file(
        "rules/door.cotl",
        &format!("place serve pack \"../door.json\"\n{RULES}"),
    );
    let lines = scratch.file(
        "rules/lines.cotl",
        "place serve lines knock\non knock {\n  out.print event.line\n}\n",
    );
    for (words, finding) in [
        (
            vec![rules.as_str(), "--place", "run"],
            "1:7 not_here the file says the place `serve`, and it is read at the place `run`"
                .to_owned(),
        ),
        (
            vec![rules.as_str(), "--pack", &bell],
            format!(
                "1:18 not_here the file names the pack of `../door.json`, and it is read with the pack of `{bell}`"
            ),
        ),
        (
            vec![rules.as_str(), "--pack", &door, "--pack", &bell],
            format!(
                "1:18 not_here the file is read with the pack of `{bell}`, which its line does not name beside its own"
            ),
        ),
        (
            vec![lines.as_str(), "--lines", "ring"],
            "1:19 not_here the file says that the lines of its source are `knock`, and it is read with `ring`"
                .to_owned(),
        ),
        // What the two say together is no source of a host of rules.
        (
            vec![rules.as_str(), "--lines", "knock"],
            "1:18 not_here a host of rules takes one source: the lines of a program, or the one pack that it gives"
                .to_owned(),
        ),
    ] {
        let mut command = vec!["check"];
        command.extend(&words);
        let checked = cotl(&command);
        assert_eq!(checked.status.code(), Some(1), "{words:?}");
        assert_eq!(found(&checked), [finding], "{words:?}");
        // Nothing else of the file is read: it has this finding alone.
        assert!(
            out(&checked).ends_with("1 file: 1 error, 0 warnings\n"),
            "{}",
            out(&checked)
        );
    }

    // A person narrows the place of the host that the line names, and the file is
    // read there: without `proc`, which `serve` has.
    let checked = cotl(&["check", &rules, "--place", &quiet]);
    assert_eq!(out(&checked), "ok: 1 file\n", "{}", err(&checked));
    let starts = scratch.file(
        "rules/starts.cotl",
        "place serve pack \"../door.json\"\non knock {\n  proc.run [\"true\"]\n}\n",
    );
    assert_eq!(out(&cotl(&["check", &starts])), "ok: 1 file\n");
    let checked = cotl(&["check", &starts, "--place", &quiet]);
    assert_eq!(checked.status.code(), Some(1));
    assert!(
        found(&checked)[0].starts_with("3:3 not_here "),
        "{}",
        out(&checked)
    );
    // The line that names the file of another place says otherwise still.
    let other = scratch.file("other.json", QUIET);
    let named = scratch.file("named.cotl", "place \"quiet.json\"\n");
    let checked = cotl(&["check", &named, "--place", &other]);
    assert_eq!(
        found(&checked),
        [format!(
            "1:7 not_here the file says the place of `quiet.json`, and it is read at the place of `{other}`"
        )]
    );

    // As a line of JSON the finding has its part of the line, and the hint.
    let json = cotl(&["check", "--json", &rules, "--place", "run"]);
    let line = out(&json);
    assert!(
        line.contains(r#""line": 1, "column": 7, "end_line": 1, "end_column": 12, "level": "error", "code": "not_here""#),
        "{line}"
    );
    assert!(
        line.contains(r#""hint": "the line and the reader say the same"#),
        "{line}"
    );
}

/// The limits of a place that may be of another host are for that host to judge: a program
/// that embeds cotl may give its files more than this tool does.
#[test]
fn the_limits_of_another_host_are_no_finding() {
    let scratch = Scratch::new("own");
    scratch.file("door.json", DOOR);
    for (name, packs, line) in [
        ("own", "door", "place \"own.json\" pack \"door.json\"\n"),
        ("bare", "out", "place \"bare.json\"\n"),
    ] {
        scratch.file(
            &format!("{name}.json"),
            &format!(
                r#"{{"place": "{name}", "level": 3, "packs": ["{packs}"], "limits": {{"text": 1073741824, "list": 50000000}}}}"#
            ),
        );
        let file = scratch.file(&format!("{name}.cotl"), line);
        let checked = cotl(&["check", &file]);
        assert_eq!(out(&checked), "ok: 1 file\n");
    }
}

#[test]
fn a_line_that_names_what_the_tool_cannot_take_is_a_finding_of_the_file() {
    let scratch = Scratch::new("cannot");
    scratch.file("door.json", DOOR);
    scratch.file("bell.json", BELL);
    scratch.file("quiet.json", QUIET);
    // A place that mounts what no place of `cotl serve` may.
    scratch.file(
        "fails.json",
        r#"{"place": "fails", "level": 3, "packs": ["out", "script"], "only": ["out.*", "script.fail"]}"#,
    );
    // A pack that a program does for `cotl run`, and a place with a higher limit than the
    // tool has.
    scratch.file(
        "tool.json",
        r#"{"pack": "tool", "version": 1, "program": ["x"], "actions": [{"name": "tool.go"}]}"#,
    );
    scratch.file(
        "raised.json",
        r#"{"place": "raised", "level": 3, "packs": ["out"], "limits": {"list": 1000001}}"#,
    );
    // A place whose error names a text with a line feed in it.
    scratch.file(
        "torn.json",
        r#"{"place": "torn", "level": 3, "packs": ["out"], "only": ["out.li\nne"]}"#,
    );
    for (name, text, findings) in [
        // What the tool cannot take stands at the part of the line that it is of: a
        // file at its name, as what it was read as, and anything else at the place.
        (
            "same.cotl",
            "place \"door.json\" pack \"door.json\"\n",
            vec![
                "1:7 not_here the file `door.json` cannot be taken as a place: `level` is missing",
            ],
        ),
        (
            "fails.cotl",
            "place \"fails.json\" pack \"door.json\"\n",
            vec![
                "1:7 not_here the file `fails.json` cannot be taken as a place: the place has more than the place `serve` may have: it mounts `script.fail`",
            ],
        ),
        // The line raises no limit of a place of `cotl run` and of `cotl serve`.
        (
            "raised-run.cotl",
            "place \"raised.json\" pack \"tool.json\"\n",
            vec![
                "1:7 not_here the file `raised.json` cannot be taken as a place: the place has more than the place `run`: `limits.list` 1000001, past 1000000",
            ],
        ),
        (
            "raised.cotl",
            "place \"raised.json\" lines knock\n",
            vec![
                "1:7 not_here the file `raised.json` cannot be taken as a place: the place has more than the place `serve` may have: `limits.list` 1000001, past 1000000",
            ],
        ),
        (
            "name.cotl",
            "place serve lines Knock\n",
            vec![
                "1:7 not_here --lines Knock: `Knock` is no name of an event: a name is words of small letters, digits and `_`, with dots between them",
            ],
        ),
        (
            "clock.cotl",
            "place serve lines clock.tick\n",
            vec![
                "1:7 not_here the place `serve`: the packs `clock` and `source` both have `clock.tick`, and the place `serve` mounts both",
            ],
        ),
        // A reason of more than one line is told by its first: a finding is a line.
        (
            "torn.cotl",
            "place \"torn.json\"\n",
            vec!["1:7 not_here the file `torn.json` cannot be taken as a place: only[0]: `out.li"],
        ),
        (
            "typo.cotl",
            "place sevre\n",
            vec!["1:7 not_here this tool has no place `sevre`"],
        ),
        (
            "nowhere.cotl",
            "place \"nowhere.json\"\n",
            vec![
                "1:7 not_here the file `nowhere.json` cannot be taken as a place: No such file or directory (os error 2)",
            ],
        ),
        (
            "no-place.cotl",
            "place \"door.json\"\n",
            vec![
                "1:7 not_here the file `door.json` cannot be taken as a place: `level` is missing",
            ],
        ),
        (
            "no-pack.cotl",
            "place serve pack \"quiet.json\"\n",
            vec![
                "1:18 not_here the file `quiet.json` cannot be taken as a pack: `pack` is missing",
            ],
        ),
        (
            "script-pack.cotl",
            "place run pack \"door.json\"\n",
            vec![
                "1:16 not_here the file `door.json` cannot be taken as a pack: the pack `door` names no `program`, and nothing here would do its actions",
            ],
        ),
        (
            "script-lines.cotl",
            "place run lines knock\n",
            vec!["1:17 not_here a script has no source, and takes no `lines`"],
        ),
        (
            "two.cotl",
            "place serve pack \"door.json\" pack \"bell.json\"\n",
            vec![
                "1:35 not_here a host of rules takes one source: the lines of a program, or the one pack that it gives",
            ],
        ),
        (
            "both.cotl",
            "place serve pack \"door.json\" lines knock\n",
            vec![
                "1:36 not_here a host of rules takes one source: the lines of a program, or the one pack that it gives",
            ],
        ),
        // What is not of the grammar is `syntax`, and the file is read where the
        // command line says: a line that is written wrongly names no place.
        (
            "none.cotl",
            "place\n",
            vec!["1:1 syntax `place` names a place: by its name, or by the file of one"],
        ),
        (
            "low.cotl",
            "let a = 1\nplace run\n",
            vec![
                "2:1 syntax `place` is the first line of a file, before its other items, and stands once",
            ],
        ),
        (
            "shared.cotl",
            "place run; let a = 1\n",
            vec!["1:1 syntax `place` begins its line, ends on it, and has the line to itself"],
        ),
        (
            "twice.cotl",
            "place run\nplace run\n",
            vec![
                "2:1 syntax `place` is the first line of a file, before its other items, and stands once",
            ],
        ),
        (
            "comment.cotl",
            "# cotl: place=serve\non knock {\n}\n",
            vec!["2:1 not_here the place `run` mounts no event, and takes no rule"],
        ),
    ] {
        let file = scratch.file(name, text);
        let checked = cotl(&["check", &file]);
        assert_eq!(checked.status.code(), Some(1), "{name}");
        assert_eq!(found(&checked), findings, "{name}: {}", out(&checked));
    }
    // The finding of a reason of more than one line is one line still.
    let torn = scratch.file("torn.cotl", "place \"torn.json\"\n");
    let said = out(&cotl(&["check", &torn]));
    assert_eq!(said.lines().count(), 2, "{said}");
    // The names that the tool has stand with the finding of one that it has not.
    let typo = scratch.file("typo.cotl", "place sevre\n");
    let json = out(&cotl(&["check", "--json", &typo]));
    assert!(json.contains(r#""nearest": ["run", "serve"]"#), "{json}");
}

#[test]
fn a_used_file_is_read_at_the_place_of_the_file_that_uses_it() {
    let scratch = Scratch::new("used");
    scratch.file("door.json", DOOR);
    // The used file says a place of its own, for when it is read alone.
    let count = scratch.file(
        "count.cotl",
        "place serve pack \"door.json\"\nfn twice(n) = n * 2\n",
    );
    let script = scratch.file(
        "script.cotl",
        "place run\nuse \"count.cotl\" as count\naction main() {\n  out.print count.twice(2)\n}\n",
    );
    let checked = cotl(&["check", &script, &count]);
    assert_eq!(out(&checked), "ok: 2 files\n", "{}", err(&checked));
    let ran = cotl(&["run", &script]);
    assert_eq!(out(&ran), "4\n", "{}", err(&ran));
}

#[test]
fn effects_and_try_read_a_file_at_the_place_that_it_says() {
    let scratch = Scratch::new("effects");
    scratch.file("door.json", DOOR);
    let rules = scratch.file(
        "door.cotl",
        "place serve pack \"door.json\"\non knock {\n  proc.run [\"true\"]\n}\n",
    );
    let effects = cotl(&["effects", &rules]);
    assert_eq!(effects.status.code(), Some(0), "{}", out(&effects));
    assert_eq!(
        out(&effects),
        format!("{rules}:3: starts: proc.run [\"true\"]; in on knock; at most 1\n")
    );
    let tried = cotl(&[
        "try",
        &format!("{rules}:2"),
        "--event",
        r#"{"event": "knock"}"#,
    ]);
    assert_eq!(tried.status.code(), Some(0), "{}", err(&tried));
    assert!(
        out(&tried).starts_with("on knock: set off\n"),
        "{}",
        out(&tried)
    );
    // A line that says otherwise is the one finding, and nothing is listed or tried.
    for command in [
        vec!["effects", rules.as_str(), "--place", "run"],
        vec!["try", &format!("{rules}:2"), "--place", "run"],
    ] {
        let wrong = cotl(&command);
        assert_eq!(wrong.status.code(), Some(2), "{command:?}");
        assert_eq!(
            found(&wrong),
            ["1:7 not_here the file says the place `serve`, and it is read at the place `run`"]
        );
    }
}

#[test]
fn check_with_fix_reads_the_fixed_text_at_the_place_of_its_line() {
    let scratch = Scratch::new("fix");
    scratch.file("door.json", DOOR);
    let rules = scratch.file(
        "door.cotl",
        "place serve pack \"door.json\"\nkeep knocks = 0\non knock when true && true {\n  set knocks += 1\n}\n",
    );
    let fixed = cotl(&["check", "--fix", &rules]);
    assert_eq!(fixed.status.code(), Some(0), "{}", out(&fixed));
    assert!(
        out(&fixed).ends_with("ok: 1 file, 1 fixed\n"),
        "{}",
        out(&fixed)
    );
    let text = std::fs::read_to_string(&rules).expect("the file is read");
    assert!(text.contains("when true and true {"), "{text}");
}

#[test]
fn check_with_fix_makes_no_file_longer_than_its_place_takes() {
    let scratch = Scratch::new("fix-most");
    let fix = |name: &str, most: usize, text: &str| {
        let place = format!(
            r#"{{"place": "door", "level": 3, "packs": ["clock"], "limits": {{"file": {most}}}}}"#
        );
        let place = scratch.file(&format!("{name}.json"), &place);
        let file = scratch.file(&format!("{name}.cotl"), text);
        let ran = cotl(&["check", "--fix", "--place", &place, &file]);
        let after = std::fs::read_to_string(&file).expect("the file is read");
        (ran.status.code(), out(&ran), after)
    };
    // `and` has one byte more than `&&`: 26 bytes where 26 are taken, and where 25 are.
    let text = "let a = true && true\n# x\n";
    assert_eq!(text.len(), 25);
    let (status, told, after) = fix("fits", 26, text);
    assert_eq!((status, after.len()), (Some(0), 26), "{told}");
    let (status, told, after) = fix("over", 25, text);
    assert_eq!((status, after.as_str()), (Some(1), text), "{told}");
    assert!(
        told.contains(":1:14: error syntax: `&&` is `and`"),
        "{told}"
    );
    // A place that takes more than a file has elsewhere: the fix is put in there.
    let long = format!("{text}{}", "# a line\n".repeat(120_000));
    assert!(long.len() > cotl_core::FILE_LIMIT);
    let (status, told, after) = fix("long", 2 << 20, &long);
    assert_eq!((status, after.len()), (Some(0), long.len() + 1), "{told}");
}

#[test]
fn cotl_run_runs_a_script_at_the_place_that_it_says() {
    let scratch = Scratch::new("run");
    let quiet = scratch.file("quiet.json", QUIET);
    scratch.file("door.json", DOOR);
    let script = scratch.file(
        "script.cotl",
        "#!/usr/bin/env -S cotl run\n# A script.\nplace run\naction main() {\n  proc.run [\"true\"]\n  out.print \"done\"\n}\n",
    );
    let ran = cotl(&["run", &script]);
    assert_eq!((out(&ran).as_str(), ran.status.code()), ("done\n", Some(0)));

    // The file of a place in the line is the place of the run, as with --place.
    let narrow = scratch.file(
        "narrow.cotl",
        "place \"quiet.json\"\naction main() {\n  out.print \"quiet\"\n}\n",
    );
    let ran = cotl(&["run", &narrow]);
    assert_eq!(
        (out(&ran).as_str(), ran.status.code()),
        ("quiet\n", Some(0))
    );
    // The command line may name the same file.
    let ran = cotl(&["run", "--place", &quiet, &narrow]);
    assert_eq!(
        (out(&ran).as_str(), ran.status.code()),
        ("quiet\n", Some(0))
    );
    // And the place holds: this one starts no program.
    let starts = scratch.file(
        "starts.cotl",
        "place \"quiet.json\"\naction main() {\n  proc.run [\"true\"]\n}\n",
    );
    // A script of the place `run` is narrowed by the place that a person gives.
    let held = cotl(&["run", "--place", &quiet, &script]);
    assert_eq!((held.status.code(), out(&held).as_str()), (Some(2), ""));
    assert!(
        err(&held).contains(
            ":5:3: error not_here: the place `quiet` does not mount the action `proc.run`"
        ),
        "{}",
        err(&held)
    );
    let held = cotl(&["run", &starts]);
    assert_eq!(held.status.code(), Some(2));
    assert!(
        err(&held).contains(
            ":3:3: error not_here: the place `quiet` does not mount the action `proc.run`"
        ),
        "{}",
        err(&held)
    );

    // A line that the host does not read at: nothing is run, and the status is 2.
    let other = scratch.file("other.json", QUIET);
    let rules = scratch.file(
        "rules.cotl",
        "place serve\naction main() {\n  out.print \"no\"\n}\n",
    );
    let pack = scratch.file(
        "pack.cotl",
        "place run pack \"door.json\"\naction main() {\n  out.print \"no\"\n}\n",
    );
    let typo = scratch.file(
        "typo.cotl",
        "place rnu\naction main() {\n  out.print \"no\"\n}\n",
    );
    let gone = scratch.file(
        "gone.cotl",
        "place \"gone.json\"\naction main() {\n  out.print \"no\"\n}\n",
    );
    for (words, said) in [
        (
            vec![rules.as_str()],
            ":1:7: error not_here: the file says the place `serve`, and `cotl run` reads a script at the place `run`\n    hint: `cotl serve FILE` is the host of a file of rules\n".to_owned(),
        ),
        (
            vec![pack.as_str()],
            ":1:16: error not_here: the file `door.json` cannot be taken as a pack: the pack `door` names no `program`, and nothing here would do its actions\n".to_owned(),
        ),
        (
            vec![typo.as_str()],
            ":1:7: error not_here: `cotl run` has no place `rnu`\n".to_owned(),
        ),
        (
            vec![gone.as_str()],
            ":1:7: error not_here: the file `gone.json` cannot be taken as a place: No such file or directory (os error 2)\n".to_owned(),
        ),
        (
            vec!["--place", &other, narrow.as_str()],
            format!(":1:7: error not_here: the file says the place of `quiet.json`, and it is read at the place of `{other}`\n"),
        ),
    ] {
        let mut command = vec!["run"];
        command.extend(&words);
        let refused = cotl(&command);
        assert_eq!(refused.status.code(), Some(2), "{words:?}");
        assert_eq!(out(&refused), "", "{words:?}");
        assert!(err(&refused).contains(&said), "{words:?}: {}", err(&refused));
    }
}

#[test]
fn cotl_serve_takes_its_source_from_the_line_of_a_file() {
    let scratch = Scratch::new("serve");
    scratch.file("door.json", DOOR);
    let lines = scratch.file(
        "lines.cotl",
        "place serve lines knock\non knock {\n  out.print f\"heard {event.line}\"\n}\n",
    );
    // The lines of the program are events of the name that the file says.
    let served = cotl(&["serve", &lines, "--", "sh", "-c", "echo one; echo two"]);
    assert_eq!(served.status.code(), Some(0), "{}", err(&served));
    assert_eq!(out(&served), "heard one\nheard two\n");
    // The command line may say the same.
    let served = cotl(&[
        "serve", &lines, "--lines", "knock", "--", "sh", "-c", "echo one",
    ]);
    assert_eq!(out(&served), "heard one\n", "{}", err(&served));

    // Files that say otherwise than the host, than the command line, or than one
    // another: nothing is started, and the status is 2.
    let script = scratch.file("script.cotl", "place run\naction main() {\n}\n");
    let door = scratch.file(
        "door.cotl",
        "place serve pack \"door.json\"\non knock {\n  out.print \"knock\"\n}\n",
    );
    let bare = scratch.file("bare.cotl", "place serve\n");
    let typo = scratch.file("typo.cotl", "place serv\n");
    for (words, said) in [
        (
            vec![script.as_str()],
            ":1:7: error not_here: the file says the place `run`, and `cotl serve` reads its files at the place `serve`\n    hint: `cotl run FILE` runs a script\n",
        ),
        (
            vec![typo.as_str()],
            ":1:7: error not_here: `cotl serve` has no place `serv`\n",
        ),
        (
            vec![lines.as_str(), "--lines", "ring", "--", "true"],
            ":1:19: error not_here: the file says that the lines of its source are `knock`, and it is read with `ring`\n",
        ),
        (
            vec![door.as_str(), lines.as_str(), "--", "true"],
            ":1:19: error not_here: a host of rules takes one source: the lines of a program, or the one pack that it gives\n",
        ),
        (
            vec![lines.as_str()],
            " names the lines of a program, and none stands after `--`\n",
        ),
        (
            vec![door.as_str(), bare.as_str()],
            " names the pack of a program, and none stands after `--`\n",
        ),
    ] {
        let mut command = vec!["serve"];
        command.extend(&words);
        let refused = cotl(&command);
        assert_eq!(
            refused.status.code(),
            Some(2),
            "{words:?}: {}",
            err(&refused)
        );
        assert_eq!(out(&refused), "", "{words:?}");
        assert!(err(&refused).contains(said), "{words:?}: {}", err(&refused));
    }
    // The place of a person narrows that of a line, and a place that a line names by
    // a file is that line's: beside it, `place serve` says otherwise.
    let quiet = scratch.file("quiet.json", QUIET);
    let served = cotl(&[
        "serve", "--place", &quiet, &lines, "--", "sh", "-c", "echo one",
    ]);
    assert_eq!(out(&served), "heard one\n", "{}", err(&served));
    let starts = scratch.file(
        "starts.cotl",
        "place serve lines knock\non knock {\n  proc.run [\"true\"]\n}\n",
    );
    let held = cotl(&["serve", "--place", &quiet, &starts, "--", "true"]);
    assert_eq!(held.status.code(), Some(2), "{}", err(&held));
    assert!(
        err(&held).contains(
            ":3:3: error not_here: the place `quiet` does not mount the action `proc.run`"
        ),
        "{}",
        err(&held)
    );
    let named = scratch.file("a.cotl", "place \"quiet.json\"\n");
    let refused = cotl(&["serve", &named, &bare]);
    assert_eq!(refused.status.code(), Some(2), "{}", err(&refused));
    assert!(
        err(&refused).contains("bare.cotl:1:7: error not_here: the file says the place `serve`, and it is read at the place of `"),
        "{}",
        err(&refused)
    );
    // With --json the finding is a line of JSON, as every finding of the host is.
    let json = cotl(&["serve", "--json", &script]);
    assert!(
        err(&json).starts_with(r#"{"kind": "finding", "file": "#)
            && err(&json).contains(r#""code": "not_here""#),
        "{}",
        err(&json)
    );
}

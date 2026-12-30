//! A script without a file (RFC 0018): `cotl run -` and `cotl run -e CODE`, and the same for
//! `cotl check` and `cotl effects` (RFC 0017).

use std::fs::{self, File};
use std::path::PathBuf;

mod common;

use common::Starts;

/// A folder of one test, which is removed when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let at = common::temp_dir().join(format!("cotl-without-{}-{name}", std::process::id()));
        fs::create_dir(&at).expect("a folder of its own");
        Self(at)
    }

    fn file(&self, name: &str, text: &str) {
        fs::write(self.0.join(name), text).expect("a file");
    }

    fn has(&self, name: &str) -> bool {
        self.0.join(name).exists()
    }

    /// The tool with these words and this input: its status, what it printed, and what it
    /// said on the standard error.
    fn tool(&self, words: &[&str], input: &str) -> (Option<i32>, String, String) {
        // The tool may end without having read its input, so the input is a file.
        self.file(".input", input);
        let mut tool = common::command(env!("CARGO_BIN_EXE_cotl"));
        tool.args(words).current_dir(&self.0);
        let ended = tool.ended_reading(File::open(self.0.join(".input")).expect("the input"));
        let text = |bytes| String::from_utf8(bytes).expect("UTF-8");
        (ended.status.code(), text(ended.stdout), text(ended.stderr))
    }

    /// What a run prints that ends well and says nothing beside it.
    fn prints(&self, words: &[&str], input: &str) -> String {
        let (status, printed, said) = self.tool(words, input);
        assert_eq!((status, &*said), (Some(0), ""), "{words:?}: {printed}");
        printed
    }

    /// What is said by a command that does nothing, up to its lines of use.
    fn refused(&self, words: &[&str], input: &str) -> String {
        let (status, printed, said) = self.tool(words, input);
        assert_eq!((status, &*printed), (Some(2), ""), "{words:?}: {said}");
        said.split("usage: ").next().unwrap_or_default().to_owned()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const LINES: &str = "action main() {\n  for l in script.lines { out.print l }\n}\n";

#[test]
fn a_script_comes_from_the_standard_input_or_from_the_next_word() {
    let folder = Folder::new("runs");
    let words = r#"action main(rest: words) { out.print join(rest, ",") }"#;
    assert_eq!(folder.prints(&["run", "-", "a", "b"], words), "a,b\n");
    // What stands behind it is the script's, as behind a file, whatever it looks like.
    let all = ["run", "-e", words, "a", "-e", "-", "--trace"];
    assert_eq!(folder.prints(&all, ""), "a,-e,-,--trace\n");
    // The input is the script's where the script is a word, and its first line may be `#!`.
    assert_eq!(folder.prints(&["run", "-e", LINES], "a\nb\n"), "a\nb\n");
    let with_a_first_line = format!("#!/usr/bin/env cotl\n{words}");
    assert_eq!(folder.prints(&["run", "-", "a"], &with_a_first_line), "a\n");
    // It is a whole file: its examples are computed first, and it has to have an action.
    let fails = "example 1 + 1 gives 3\naction main() { out.print 1 }";
    assert!(
        folder
            .refused(&["run", "-e", fails], "")
            .starts_with("-e:1:")
    );
    assert!(
        folder
            .refused(&["run", "-e", "out.print 1"], "")
            .starts_with("-e:1:1: error")
    );
    let said = folder.refused(&["run", "-e"], "");
    assert_eq!(said, "cotl run: -e takes the text of a script\n");
    // The tool's options stand before it.
    let traced = folder.tool(
        &["run", "--trace", "-e", "action main() { out.print 1 }"],
        "",
    );
    assert_eq!(
        traced,
        (Some(0), "1\n".to_owned(), "-e:1: out.print 1\n".to_owned())
    );
    let dry = folder.tool(
        &["run", "--dry-run", "-"],
        "action main() { file.remove \"x\" }",
    );
    assert_eq!(
        (dry.0, &*dry.1),
        (Some(0), "-:1: file.remove \"x\"\n"),
        "{}",
        dry.2
    );
}

#[test]
fn a_script_that_was_read_from_the_input_has_no_input() {
    let folder = Folder::new("input");
    let because = "reads the standard input, which the script itself was read from: \
                   give the script with -e, or as a file\n";
    // Nothing is done before it is refused.
    let writes =
        format!("# script.input\naction first() {{ file.write \"made\" text=\"\" }}\n{LINES}");
    let said = folder.refused(
        &["run", "-"],
        &writes.replace("main() {", "main() {\n  first"),
    );
    assert_eq!(said, format!("-:5: `script.lines` {because}"));
    assert!(!folder.has("made"));
    for (fact, takes) in [("script.input", "text"), ("script.bytes", "bytes")] {
        let reads = format!("action main() {{\n  let {takes}s = {fact}\n}}");
        let said = folder.refused(&["run", "--dry-run", "-"], &reads);
        assert_eq!(said, format!("-:2: `{fact}` {because}"));
    }
    // Neither has a file that it uses.
    folder.file("reads.cotl", "\nfn all() = script.input\n");
    let uses = "use \"reads.cotl\" as r\naction main() { out.print r.all() }";
    let said = folder.refused(&["run", "-"], uses);
    assert_eq!(said, format!("reads.cotl:2: `script.input` {because}"));
    assert_eq!(folder.prints(&["run", "-e", uses], "given"), "given\n");
    // What it starts reads no rest of the script, and what a step gives it.
    let starts =
        "action main() {\n  proc.run [\"wc\", \"-c\"]\n  proc.run [\"cat\"] input=\"x\\n\"\n}";
    let printed = folder.prints(&["run", "-"], starts);
    assert_eq!(printed.split_whitespace().collect::<Vec<_>>(), ["0", "x"]);
    // Not even what is written behind the script while it runs, as at a terminal.
    let more = "action main() {\n  file.write \".input\" text=\"more\" append=true\n  \
                proc.run [\"cat\"]\n}\n";
    assert_eq!(folder.prints(&["run", "-"], more), "");
    assert_eq!(folder.prints(&["run", "-e", more], ""), "more");
}

#[test]
fn a_script_without_a_file_has_the_folder_that_it_is_run_in_and_no_path() {
    let folder = Folder::new("folder");
    let same = "action main() { out.print script.dir == script.cwd }";
    assert_eq!(folder.prints(&["run", "-e", same], ""), "true\n");
    assert_eq!(folder.prints(&["run", "-"], same), "true\n");
    let (status, _, said) = folder.tool(
        &["run", "-e", "action main() { out.print script.path }"],
        "",
    );
    assert_eq!(status, Some(1));
    assert!(
        said.starts_with("-e:1: not_there: `script.path`: "),
        "{said}"
    );
    let other = "action main() { out.print script.path ?? \"none\" }";
    assert_eq!(folder.prints(&["run", "-"], other), "none\n");
    // The paths that it names begin there, and those of what it uses in the folder of that.
    fs::create_dir(folder.0.join("lib")).expect("a folder");
    folder.file(
        "lib/a.cotl",
        "use \"b.cotl\" as b\nfn two() = b.one() + 1\n",
    );
    folder.file("lib/b.cotl", "fn one() = 1\n");
    folder.file(
        "small.place.json",
        r#"{"place": "small", "level": 3, "packs": ["out"]}"#,
    );
    let uses =
        "place \"small.place.json\"\nuse \"lib/a.cotl\" as a\naction main() { out.print a.two() }";
    assert_eq!(folder.prints(&["run", "-"], uses), "2\n");
    assert_eq!(folder.prints(&["run", "-e", uses], ""), "2\n");
    // Each process that does a part of it reads the same text.
    let apart = "use \"lib/b.cotl\" as b\naction one(n: int) { return n + b.one() }\n\
                 action main() {\n  one n each n in [1, 2, 3] parallel 3 as all\n  \
                 out.print sum(all)\n}";
    for way in ["threads", "processes", "turns"] {
        let words = ["run", "--parallel", way, "-"];
        assert_eq!(folder.prints(&words, apart), "9\n", "{way}");
    }
}

#[test]
fn a_file_of_such_a_name_is_named_by_a_path() {
    let folder = Folder::new("names");
    folder.file("-", "action main() { out.print \"the file\" }");
    folder.file("-e", "action main() { out.print script.path ends \"/-e\" }");
    assert_eq!(folder.prints(&["run", "./-"], ""), "the file\n");
    assert_eq!(folder.prints(&["run", "--", "-"], ""), "the file\n");
    assert_eq!(folder.prints(&["run", "--", "-e"], ""), "true\n");
    folder.file("-e", "action main() { out.prin 1 }");
    for command in ["run", "check"] {
        let (_, printed, said) = folder.tool(&[command, "--", "-e"], "");
        assert!(
            (printed + &said).starts_with("./-e:1:17: error"),
            "{command}"
        );
    }
    // A script without a file is another than a file of that name, which it may use by a link.
    for name in ["-", "-e"] {
        folder.file(name, "fn name() = \"the file\"");
        let link = format!("link{name}.cotl");
        std::os::unix::fs::symlink(name, folder.0.join(&link)).expect("a link");
        let uses = format!("use \"{link}\" as f\naction main() {{ out.print f.name() }}");
        for command in ["check", "effects", "run"] {
            for words in [&[command, "-"][..], &[command, "-e", &uses]] {
                folder.prints(words, &uses);
            }
        }
    }
    let checked = folder.prints(&["check", "--", "-", "-e"], "");
    assert_eq!(checked, "ok: 2 files\n");
}

#[test]
fn a_recording_is_played_with_the_script_given_in_any_way() {
    let folder = Folder::new("recorded");
    let script = "action main() {\n  for l in script.lines { out.print l }\n  \
                  out.print script.path ?? \"no path\"\n}\n";
    let printed = folder.prints(&["run", "--record", "made.jsonl", "-e", script], "a\nb\n");
    assert_eq!(printed, "a\nb\nno path\n");
    let recorded = fs::read_to_string(folder.0.join("made.jsonl")).expect("the recording");
    let head = recorded.lines().next().unwrap_or_default();
    assert!(
        !head.contains("script.path") && head.contains("script.dir"),
        "{head}"
    );
    // The input is that of the recording, so `-` is not refused.
    folder.file("saved.cotl", script);
    let changed = script.replace("out.print l ", "out.print f\"{l}!\" ");
    let replay = ["run", "--replay", "made.jsonl"];
    assert_eq!(
        folder.prints(&[&replay[..], &["-"]].concat(), script),
        printed
    );
    assert_eq!(
        folder.prints(&[&replay[..], &["-e", script]].concat(), ""),
        printed
    );
    assert_eq!(
        folder.prints(&[&replay[..], &["saved.cotl"]].concat(), ""),
        printed
    );
    let (status, said, _) = folder.tool(&[&replay[..], &["-"]].concat(), &changed);
    assert_eq!((status, &*said), (Some(0), "a!\nb!\nno path\n"));
    // One that comes to ask for its path has none, as when it was recorded.
    let asks = "action main() { out.print script.path ?? \"none\" }";
    let dir = "action main() { let d = script.dir }";
    folder.prints(&["run", "--record", "no-path.jsonl", "-e", dir], "");
    let said = folder.prints(&["run", "--replay", "no-path.jsonl", "-e", asks], "");
    assert_eq!(said, "none\n");
    // One that had a file has its path in the recording.
    folder.prints(&["run", "--record", "of-file.jsonl", "saved.cotl"], "a\n");
    let path = folder.prints(&["run", "--replay", "of-file.jsonl", "-"], script);
    assert!(path.ends_with("/saved.cotl\n"), "{path}");
}

#[test]
fn check_and_effects_read_a_text_in_the_place_of_a_file() {
    let folder = Folder::new("read");
    let clean = "ok: 1 file\n";
    assert_eq!(folder.prints(&["check", "-"], LINES), clean);
    assert_eq!(folder.prints(&["check", "-e", LINES], ""), clean);
    let (status, said, _) = folder.tool(&["check", "-"], "action main() {\n  out.prin 1\n}");
    assert_eq!(status, Some(1));
    assert!(said.starts_with("-:2:3: error no_action: "), "{said}");
    let (status, said, _) = folder.tool(&["check", "--json", "-e", "x"], "");
    assert_eq!(status, Some(1));
    assert!(said.contains(r#""file": "-e""#), "{said}");
    let place = "place serve\non clock.tick 1h { out.print 1 }";
    assert_eq!(folder.prints(&["check", "-"], place), clean);

    let removes = "action main() { file.remove \"x\" }";
    let listed = "-:1: removes: file.remove \"x\"; in main; at most 1\n";
    assert_eq!(folder.prints(&["effects", "-"], removes), listed);
    let listed = folder.prints(&["effects", "--json", "-e", removes], "");
    folder.file("approved.json", &listed);
    folder.file("saved.cotl", removes);
    let since = |rest: &[&str], input: &str| {
        folder.tool(
            &[&["effects", "--since", "approved.json"], rest].concat(),
            input,
        )
    };
    // What it is given by is no difference.
    let same = "0 added, 0 gone, 0 with other answers, 1 the same\n";
    for (rest, input) in [
        (&["-"][..], removes),
        (&["-e", removes], ""),
        (&["saved.cotl"], ""),
    ] {
        let answer = (Some(0), same.to_owned(), String::new());
        assert_eq!(since(rest, input), answer, "{rest:?}");
    }
    let (status, said, _) = since(&["-"], &removes.replace('x', "y"));
    assert_eq!(status, Some(1), "{said}");
    assert!(said.contains("+ -:1: removes: file.remove \"y\""), "{said}");

    // It stands alone, and there is no file to write into.
    let alone = "`-` and -e give one text in the place of a file, and nothing stands beside it\n";
    let beside: [&[&str]; 5] = [
        &["saved.cotl", "-"],
        &["-", "saved.cotl"],
        &["-", "-"],
        &["-e", removes, "-"],
        &["-e", removes, "-e", removes],
    ];
    for command in ["check", "effects"] {
        for rest in beside {
            let said = folder.refused(&[&[command], rest].concat(), removes);
            assert_eq!(said, format!("cotl {command}: {alone}"), "{rest:?}");
        }
    }
    let said = folder.refused(&["check", "--fix", "-"], removes);
    assert_eq!(
        said,
        "cotl check: --fix writes into a file, and a text in its place has none\n"
    );
    // Another command takes no text.
    let (status, _, said) = folder.tool(&["describe", "-e", removes], "");
    assert_eq!(status, Some(2));
    assert!(
        said.starts_with("cotl describe: no option is named -e: "),
        "{said}"
    );
}

/// A text that is no UTF-8 or too long is refused with what it is, not as a file.
#[test]
fn an_input_that_is_no_text_is_told() {
    let folder = Folder::new("no-text");
    fs::write(folder.0.join("bytes"), [0xff, 0xfe]).expect("a file");
    for command in ["run", "check", "effects"] {
        let mut tool = common::command(env!("CARGO_BIN_EXE_cotl"));
        tool.args([command, "-"]).current_dir(&folder.0);
        let ended = tool.ended_reading(File::open(folder.0.join("bytes")).expect("the bytes"));
        assert_eq!(ended.status.code(), Some(2), "{command}");
        let said = String::from_utf8_lossy(&ended.stderr);
        assert_eq!(
            said,
            format!("cotl {command}: the standard input is not UTF-8\n")
        );
    }
}

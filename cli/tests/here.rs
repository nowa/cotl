//! `script.here`, the folder of the file in which it is written (RFC 0018, "The packs out and
//! script", and RFC 0019, "The place"): in a script and in what it uses, in a run that is
//! done again from its recording, and in a play of rules.

mod common;

use std::fs;
use std::path::PathBuf;

use common::Starts;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let at = common::temp_dir().join(format!("cotl-here-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&at);
        fs::create_dir_all(at.join("app/lib")).expect("a folder of its own");
        // Links are followed: the folder of a test may lie behind one.
        Self(at.canonicalize().expect("the folder"))
    }

    fn file(&self, name: &str, text: &str) {
        fs::write(self.0.join(name), text).expect("a file");
    }

    fn at(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }

    /// The tool in this folder: its status, what it printed, and what it said beside it.
    fn tool(&self, words: &[&str]) -> (Option<i32>, String, String) {
        let mut tool = common::command(env!("CARGO_BIN_EXE_cotl"));
        let ended = tool.args(words).current_dir(&self.0).ended();
        let text = |bytes| String::from_utf8(bytes).expect("UTF-8");
        (ended.status.code(), text(ended.stdout), text(ended.stderr))
    }

    /// What is printed where all goes well.
    fn prints(&self, words: &[&str]) -> String {
        let (status, printed, said) = self.tool(words);
        assert_eq!((status, &*said), (Some(0), ""), "{words:?}: {printed}");
        printed
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A file that reads what lies beside it, and one that uses it from another folder.
fn with_table(name: &str) -> Folder {
    let folder = Folder::new(name);
    folder.file("app/lib/table.txt", "red\n");
    folder.file(
        "app/lib/table.cotl",
        "let at = script.here\n\nfn row() = trim(file.read(path.join(script.here, \"table.txt\")))\n\naction shows(x: int) {\n  out.print f\"{x}: {script.here}\"\n}\n",
    );
    folder.file(
        "app/main.cotl",
        "use \"lib/table.cotl\" as table\n\naction main() {\n  out.print script.here\n  out.print table.at\n  out.print table.row()\n  table.shows x each x in [1, 2] parallel 2\n}\n",
    );
    folder
}

/// What `main.cotl` prints in a folder. The uses side by side print in any order.
fn sorted(printed: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = printed.lines().collect();
    lines.sort_unstable();
    lines
}

fn expected(folder: &Folder, at: &str) -> Vec<String> {
    let lib = folder.at(&format!("{at}/lib"));
    let mut lines = vec![
        folder.at(at),
        lib.clone(),
        "red".to_owned(),
        format!("1: {lib}"),
        format!("2: {lib}"),
    ];
    lines.sort_unstable();
    lines
}

#[test]
fn a_used_file_reads_what_lies_beside_it() {
    let folder = with_table("used");
    let expected = expected(&folder, "app");
    assert_eq!(sorted(&folder.prints(&["run", "app/main.cotl"])), expected);
    // Nothing of it depends on the folder in which the run began, or on the way to the file.
    std::os::unix::fs::symlink(folder.0.join("app/main.cotl"), folder.0.join("link"))
        .expect("a link");
    assert_eq!(sorted(&folder.prints(&["run", "./link"])), expected);
}

/// In the script it is `script.dir`, also where there is no file: then both are the folder in
/// which the command was started. What such a script uses has its own.
#[test]
fn a_script_without_a_file_is_in_the_folder_of_its_start() {
    let folder = with_table("without");
    let code = "use \"app/lib/table.cotl\" as table\naction main() {\n  out.print script.here == script.cwd and script.here == script.dir\n  out.print table.at\n}";
    let printed = folder.prints(&["run", "-e", code]);
    assert_eq!(printed, format!("true\n{}\n", folder.at("app/lib")));
}

/// A dry run knows it, and what is assumed stands in its place.
#[test]
fn a_dry_run_knows_it() {
    let folder = with_table("dry");
    folder.file(
        "app/two.cotl",
        "use \"lib/table.cotl\" as table\n\naction main() {\n  out.print f\"{script.here} {table.at}\"\n}\n",
    );
    let (app, lib) = (folder.at("app"), folder.at("app/lib"));
    let printed = folder.prints(&["run", "--dry-run", "app/two.cotl"]);
    assert!(printed.contains(&format!("{app} {lib}")), "{printed}");
    let assumed = ["run", "--dry-run", "--assume", "script.here=\"/x\""];
    let printed = folder.prints(&[&assumed[..], &["app/two.cotl"]].concat());
    assert!(printed.contains("/x /x"), "{printed}");
    assert!(!printed.contains(&lib), "{printed}");
}

/// A replay gives the folders of then: to the script as it was, and to a changed one that asks
/// for more than the recorded run did.
#[test]
fn a_replay_has_the_folders_of_then() {
    let folder = with_table("replay");
    let then = expected(&folder, "app");
    let printed = folder.prints(&["run", "--record", "rec", "app/main.cotl"]);
    assert_eq!(sorted(&printed), then);
    fs::rename(folder.0.join("app"), folder.0.join("moved")).expect("another folder");
    let printed = folder.prints(&["run", "--replay", "rec", "moved/main.cotl"]);
    assert_eq!(sorted(&printed), then);
    // A file beside the folder of the script: the way to it goes up.
    fs::create_dir(folder.0.join("beside")).expect("a folder");
    folder.file("beside/other.cotl", "let at = script.here\n");
    folder.file(
        "moved/main.cotl",
        "use \"lib/table.cotl\" as table\nuse \"../beside/other.cotl\" as other\n\naction main() {\n  let all = [script.here, table.at, other.at]\n  out.print join(all, \" \")\n}\n",
    );
    let (_, printed, said) = folder.tool(&["run", "--replay", "rec", "moved/main.cotl"]);
    let all = [folder.at("app"), folder.at("app/lib"), folder.at("beside")];
    assert!(
        format!("{printed}{said}").contains(&all.join(" ")),
        "{printed}\n{said}"
    );
}

const RULES: &str = "\
place serve lines go

use \"lib/table.cotl\" as table

on go when table.at != \"\" { out.print f\"{script.here} {table.at}\" }
";

/// What the calls of a play print.
fn texts(play: &str) -> Vec<&str> {
    play.lines()
        .filter_map(|line| line.split_once(": out.print \""))
        .map(|(_, said)| said.split('"').next().unwrap_or(said))
        .collect()
}

/// A rule reads it as a script does. A play of its recording gives the folders of then, and a
/// play of other events those of now.
#[test]
fn rules_have_it_and_so_has_a_play() {
    let folder = with_table("serve");
    folder.file("app/rules.cotl", RULES);
    let then = format!("{} {}", folder.at("app"), folder.at("app/lib"));
    let served = [
        "serve",
        "--record",
        "rec",
        "app/rules.cotl",
        "--",
        "echo",
        "x",
    ];
    assert_eq!(folder.prints(&served), format!("{then}\n"));
    let recording = fs::read_to_string(folder.0.join("rec")).expect("the recording");
    assert!(!recording.contains("script.here"), "{recording}");
    fs::rename(folder.0.join("app"), folder.0.join("moved")).expect("another folder");
    let play = folder.prints(&["try", "--events", "rec", "moved/rules.cotl"]);
    assert_eq!(texts(&play), [then], "{play}");
    folder.file("events", "{\"at\": 0, \"event\": \"go\", \"fields\": {}}\n");
    let play = folder.prints(&["try", "--events", "events", "moved/rules.cotl"]);
    let now = format!("{} {}", folder.at("moved"), folder.at("moved/lib"));
    assert_eq!(texts(&play), [now], "{play}");
    let assumed = [
        "try",
        "--assume",
        "script.here=\"/x\"",
        "--events",
        "events",
    ];
    let play = folder.prints(&[&assumed[..], &["moved/rules.cotl"]].concat());
    assert_eq!(texts(&play), ["/x /x"], "{play}");
}

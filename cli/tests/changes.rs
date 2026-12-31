//! The event `file.changed` of `cotl serve` (RFC 0019, "Files that change"), on files that
//! are made, written, renamed and removed while the host runs.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

mod common;

use common::{Printed, Running, Starts};

/// A folder of one test, in which its host works. It is removed when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = common::temp_dir().join(format!("cotl-changes-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).expect("the folder is made");
        Self(folder)
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().expect("a folder")).expect("the folder is made");
        fs::write(path, text).expect("the file is written");
    }

    fn remove(&self, name: &str) {
        fs::remove_file(self.0.join(name)).expect("the file is removed");
    }

    fn rename(&self, from: &str, to: &str) {
        fs::rename(self.0.join(from), self.0.join(to)).expect("it is renamed");
    }

    /// The host on a file of rules in this folder.
    fn host(&self, words: &[&str], rules: &str) -> Command {
        fs::write(self.0.join("rules.cotl"), rules).expect("the rules are written");
        let mut host = common::command(env!("CARGO_BIN_EXE_cotl"));
        host.args(["serve", "rules.cotl"]).args(words);
        host.current_dir(&self.0);
        host
    }

    /// Starts the host and gives what it prints, once it takes its signals: what is there by
    /// then is no change.
    fn starts(&self, words: &[&str], rules: &str) -> Host {
        Host::of(&mut self.host(words, rules))
    }

    fn refused(&self, rules: &str) -> (Option<i32>, String) {
        let output: Output = self.host(&[], rules).ended();
        let said = String::from_utf8(output.stderr).expect("UTF-8");
        (output.status.code(), said)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A host that runs, and what it prints.
struct Host {
    host: Running,
    out: Printed<std::process::ChildStdout>,
    errors: Printed<std::process::ChildStderr>,
}

impl Host {
    fn of(host: &mut Command) -> Self {
        let mut host = host
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .started();
        let out = Printed::of(host.stdout.take().expect("its output"));
        let errors = Printed::of(host.stderr.take().expect("its errors"));
        common::takes_signals(host.id());
        Self { host, out, errors }
    }

    /// Ends the host as a person does, and gives how it ended.
    fn ends(self) -> Option<i32> {
        let sent = Command::new("kill")
            .arg(self.host.id().to_string())
            .status();
        assert!(sent.expect("kill starts").success());
        self.host
            .ended_within(Duration::from_secs(20))
            .status
            .code()
    }
}

/// Prints the paths of each event on a line.
const SAYS: &str =
    "on file.changed \"src/**/*.rs\" mode queue 9 { out.print join(event.paths, \" \") }\n";

#[test]
fn an_event_has_the_files_that_are_not_as_they_were() {
    let folder = Folder::new("kinds");
    folder.write("src/a.rs", "a");
    folder.write("src/deep/b.rs", "b");
    folder.write("src/.hidden/c.rs", "c");
    folder.write("src/notes.txt", "");
    let mut host = folder.starts(&[], SAYS);

    // Written, with another size, or with the same one and at another time.
    folder.write("src/a.rs", "aa");
    assert_eq!(host.out.line(), "src/a.rs\n");
    folder.write("src/a.rs", "bb");
    assert_eq!(host.out.line(), "src/a.rs\n");
    // Made, and in a folder that was not there.
    folder.write("src/new/far/d.rs", "d");
    assert_eq!(host.out.line(), "src/new/far/d.rs\n");
    folder.write("src/new/far/d.rs", "dd");
    assert_eq!(host.out.line(), "src/new/far/d.rs\n");
    // Another file under the name, as an editor leaves one.
    folder.write("src/.a.rs.swp", "cc");
    folder.rename("src/.a.rs.swp", "src/a.rs");
    assert_eq!(host.out.line(), "src/a.rs\n");
    // Renamed, and removed: both names, and in order.
    folder.rename("src/a.rs", "src/z.rs");
    assert_eq!(host.out.line(), "src/a.rs src/z.rs\n");
    folder.remove("src/z.rs");
    assert_eq!(host.out.line(), "src/z.rs\n");
    // A whole folder that goes elsewhere, and one that comes.
    folder.rename("src/new", "src/old");
    assert_eq!(host.out.line(), "src/new/far/d.rs src/old/far/d.rs\n");
    folder.rename("src/old", "old");
    assert_eq!(host.out.line(), "src/old/far/d.rs\n");
    folder.write("old/far/d.rs", "elsewhere");
    // What the pattern does not fit, a mode, and a reading set nothing off, and neither does
    // a folder of a fitting name. The next event has the next change alone.
    folder.write("src/notes.txt", "n");
    folder.write("src/.hidden/c.rs", "cc");
    fs::create_dir(folder.0.join("src/folder.rs")).expect("a folder");
    let deep = folder.0.join("src/deep/b.rs");
    let mode = std::os::unix::fs::PermissionsExt::from_mode(0o600);
    fs::set_permissions(&deep, mode).expect("a mode");
    fs::read(&deep).expect("it is read");
    std::thread::sleep(Duration::from_millis(200));
    folder.write("src/deep/b.rs", "bb");
    assert_eq!(host.out.line(), "src/deep/b.rs\n");
    assert_eq!(host.ends(), Some(0));
}

#[test]
fn each_rule_has_the_paths_that_it_asks_for_and_one_event_for_all_of_them() {
    let folder = Folder::new("rules");
    folder.write("src/a.rs", "");
    folder.write("docs/a.md", "");
    folder.write("Cargo.toml", "");
    let mut host = folder.starts(
        &[],
        r#"on file.changed "src/*.rs" { out.print f"code {join(event.paths, " ")}" }
on file.changed "docs/*" { out.print f"docs {join(event.paths, " ")}" }
on file.changed "src/*.rs", file.changed "Cargo.toml", file.changed "./docs/../lock" {
  out.print f"all {join(event.paths, " ")} {event.time <= clock.now}"
}
"#,
    );
    // Two savings and one that no rule is of, all of one moment.
    common::while_it_stands(host.host.id(), || {
        folder.write("src/a.rs", "a");
        folder.write("Cargo.toml", "[package]");
        folder.write("README", "");
    });
    let mut said = [host.out.line(), host.out.line()];
    said.sort_unstable();
    assert_eq!(said, ["all Cargo.toml src/a.rs true\n", "code src/a.rs\n"]);
    folder.write("docs/b.md", "b");
    assert_eq!(host.out.line(), "docs docs/b.md\n");
    // A file that a pattern names alone may come to be there.
    folder.write("lock", "");
    assert_eq!(host.out.line(), "all ./docs/../lock true\n");
    assert_eq!(host.ends(), Some(0));
}

#[test]
fn what_changes_without_an_end_is_told_each_second() {
    let folder = Folder::new("busy");
    folder.write("src/a.rs", "");
    let mut host = folder.starts(
        &[],
        "on file.changed \"src/*\" mode queue 99 { out.print event.time }\n",
    );
    let path = folder.0.join("src/a.rs");
    let writes = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    let goes_on = writes.clone();
    let writer = std::thread::spawn(move || {
        let (mut last, mut longest) = (std::time::Instant::now(), Duration::ZERO);
        for turn in 0u64.. {
            if !goes_on.load(std::sync::atomic::Ordering::SeqCst) {
                break;
            }
            fs::write(&path, turn.to_string()).expect("it is written");
            longest = longest.max(last.elapsed());
            last = std::time::Instant::now();
            std::thread::sleep(Duration::from_millis(10));
        }
        longest
    });
    let began = std::time::Instant::now();
    for _ in 0..3 {
        assert_ne!(host.out.line(), "");
    }
    let took = began.elapsed();
    writes.store(false, std::sync::atomic::Ordering::SeqCst);
    let longest = writer.join().expect("the writer");
    // On a machine with much to do the writer may rest as long as the host waits for quiet.
    assert!(
        took >= Duration::from_millis(2800) || longest >= Duration::from_millis(40),
        "{took:?}, and the longest rest was {longest:?}"
    );
    assert_eq!(host.ends(), Some(0));
}

/// On macOS each file that is watched is an open one, and the host asks the system for more
/// than it was given. A program that it starts has what the host had.
#[test]
fn many_files_are_watched_where_few_may_be_open() {
    let folder = Folder::new("few");
    for file in 0..400 {
        folder.write(&format!("src/{file}.rs"), "");
    }
    let rules = "on file.changed \"src/*\" { proc.run [\"sh\", \"-c\", \"ulimit -Sn\"] }\n";
    fs::write(folder.0.join("rules.cotl"), rules).expect("the rules are written");
    let mut host = common::command("sh");
    host.args(["-c", "ulimit -Sn 300; exec \"$0\" \"$@\""]);
    host.args([env!("CARGO_BIN_EXE_cotl"), "serve", "rules.cotl"]);
    let mut host = Host::of(host.current_dir(&folder.0));
    folder.write("src/399.rs", "written");
    assert_eq!(host.out.line(), "300\n");
    assert_eq!(host.ends(), Some(0));
}

#[test]
fn what_changes_while_the_host_ends_sets_nothing_off() {
    let folder = Folder::new("ends");
    folder.write("src/a.rs", "");
    let mut host = folder.starts(
        &[],
        "on file.changed \"src/a.rs\" {\n  defer { proc.run [\"sh\", \"-c\", \"echo b > src/b.rs; sleep 0.5; echo done\"] }\n  out.print \"waits\"\n  wait 1h\n}\non file.changed \"src/b.rs\" { out.print \"set off\" }\n",
    );
    folder.write("src/a.rs", "a");
    assert_eq!(host.out.line(), "waits\n");
    let sent = Command::new("kill")
        .arg(host.host.id().to_string())
        .status();
    assert!(sent.expect("kill starts").success());
    assert_eq!(host.out.line(), "done\n");
    assert_eq!(host.out.line(), "");
    let ended = host.host.ended_within(Duration::from_secs(20));
    assert_eq!(ended.status.code(), Some(0));
}

#[test]
fn a_folder_that_goes_is_watched_again_once_it_is_back() {
    let folder = Folder::new("gone");
    folder.write("src/a.rs", "a");
    folder.write("src/deep/b.rs", "b");
    let mut host = folder.starts(&[], SAYS);
    folder.rename("src", "away");
    assert_eq!(host.out.line(), "src/a.rs src/deep/b.rs\n");
    assert_eq!(
        host.errors.line(),
        "cotl serve: `file.changed \"src/**/*.rs\"`: the folder `src` has gone, and is watched again once it is back\n"
    );
    // The files of the folder under its other name are none of the pattern.
    folder.write("away/a.rs", "aa");
    folder.write("src/c.rs", "c");
    assert_eq!(host.out.line(), "src/c.rs\n");
    // Removed and made anew at once, which may have the same number for the system.
    fs::remove_dir_all(folder.0.join("src")).expect("it is removed");
    folder.write("src/deep/b.rs", "b");
    assert_eq!(host.out.line(), "src/c.rs src/deep/b.rs\n");
    folder.write("src/deep/b.rs", "bb");
    assert_eq!(host.out.line(), "src/deep/b.rs\n");
    assert_eq!(host.ends(), Some(0));
}

/// Where no more may be open than that, the host watches fewer and leaves some for its rules.
#[cfg(target_os = "macos")]
#[test]
fn where_few_files_may_be_open_the_rules_have_some() {
    let folder = Folder::new("fewer");
    for file in 0..100 {
        folder.write(&format!("src/{file}.rs"), "");
    }
    let rules = "on file.changed \"src/*\" mode queue 99 { proc.run [\"echo\", event.paths[0]] }\n";
    fs::write(folder.0.join("rules.cotl"), rules).expect("the rules are written");
    let host = || {
        let mut host = common::command("sh");
        host.args(["-c", "ulimit -n 300; exec \"$0\" \"$@\""]);
        host.args([env!("CARGO_BIN_EXE_cotl"), "serve", "rules.cotl"]);
        host.current_dir(&folder.0);
        host
    };
    let mut running = Host::of(&mut host());
    folder.write("src/0.rs", "written");
    assert_eq!(running.out.line(), "src/0.rs\n");
    for file in 0..300 {
        folder.write(&format!("src/more-{file}.rs"), "");
    }
    let said = "cotl serve: `file.changed \"src/*\"`: the system lets the host watch no more than 150 folders and files";
    assert_eq!(
        running.errors.line(),
        format!("{said}: what comes to be there now sets nothing off\n")
    );
    folder.write("src/99.rs", "written");
    while running.out.line() != "src/99.rs\n" {}
    assert_eq!(running.ends(), Some(0));
    // There are too many for a host that begins now.
    let output = host().ended();
    assert_eq!(output.status.code(), Some(2));
    let words = String::from_utf8(output.stderr).expect("UTF-8");
    assert!(
        words.contains("the host watch no more than 150 folders and files"),
        "{words}"
    );
}

/// The folder of the host lies in none that is watched, so the system does not say when it can
/// be seen again.
#[test]
fn the_folder_of_the_host_is_watched_again_once_it_can_be_seen() {
    let folder = Folder::new("shut");
    folder.write("a.txt", "a");
    let mut host = folder.starts(
        &[],
        "on file.changed \"*.txt\" mode queue 9 { out.print join(event.paths, \" \") }\n",
    );
    let mode = |mode: u32| {
        let mode = std::os::unix::fs::PermissionsExt::from_mode(mode);
        fs::set_permissions(&folder.0, mode).expect("a mode");
    };
    mode(0o000);
    let is_root = fs::metadata(folder.0.join("a.txt")).is_ok();
    if is_root {
        mode(0o700);
        println!("not run: root goes into every folder");
        return;
    }
    let line = host.errors.line();
    mode(0o700);
    assert_eq!(
        line,
        "cotl serve: `file.changed \"*.txt\"`: the folder `.` has gone, and is watched again once it is back\n"
    );
    // Its files count as removed, and are there again.
    assert_eq!(host.out.line(), "a.txt\n");
    assert_eq!(host.out.line(), "a.txt\n");
    folder.write("b.txt", "b");
    assert_eq!(host.out.line(), "b.txt\n");
    assert_eq!(host.ends(), Some(0));
}

#[test]
fn what_a_link_leads_to_is_what_changes() {
    let folder = Folder::new("links");
    let link = |to: &str, at: &str| {
        std::os::unix::fs::symlink(to, folder.0.join(at)).expect("a link");
    };
    folder.write("one/set.toml", "1");
    folder.write("two/set.toml", "2");
    folder.write("elsewhere/far.toml", "far");
    fs::create_dir(folder.0.join("conf")).expect("a folder");
    link("../one", "conf/now");
    link("now/set.toml", "conf/set.toml");
    link("../elsewhere/far.toml", "conf/far.toml");
    link("one", "current");
    let mut host = folder.starts(
        &[],
        "on file.changed \"conf/*.toml\" { out.print join(event.paths, \" \") }\non file.changed \"current/*\" { out.print join(event.paths, \" \") }\n",
    );
    // The file that a link leads to is written where it lies.
    folder.write("elsewhere/far.toml", "further");
    assert_eq!(host.out.line(), "conf/far.toml\n");
    // A link in the middle leads elsewhere, as a new release is put in the place of the old.
    link("../two", "conf/next");
    folder.rename("conf/next", "conf/now");
    folder.write("one/set.toml", "11");
    let mut said = [host.out.line(), host.out.line()];
    said.sort_unstable();
    assert_eq!(said, ["conf/set.toml\n", "current/set.toml\n"]);
    // And the folder itself is a link.
    link("two", "then");
    folder.rename("then", "current");
    assert_eq!(host.out.line(), "current/set.toml\n");
    assert_eq!(host.ends(), Some(0));
}

#[test]
fn a_pattern_that_cannot_be_watched_starts_nothing() {
    let folder = Folder::new("refused");
    let pattern =
        "`file.changed` is asked for a pattern of paths, as `file.changed \"src/**/*.rs\"`";
    for (rules, why) in [
        ("on file.changed { }\n", pattern.to_owned()),
        ("on file.changed \"\" { }\n", pattern.to_owned()),
        ("on file.changed \"/\" { }\n", pattern.to_owned()),
        (
            "on file.changed \"src/**/*.rs\" { }\n",
            "`file.changed \"src/**/*.rs\"`: the folder `src` is not there".to_owned(),
        ),
        (
            "on file.changed \"rules.cotl/*\" { }\n",
            "`file.changed \"rules.cotl/*\"`: the folder `rules.cotl` is not there".to_owned(),
        ),
    ] {
        let (status, said) = folder.refused(rules);
        assert_eq!(said, format!("rules.cotl:1: {why}\n"), "{rules}");
        assert_eq!(status, Some(2), "{rules}");
    }
    // A script has no such event, and is told whose it is.
    let mut check = common::command(env!("CARGO_BIN_EXE_cotl"));
    folder.host(&[], SAYS);
    let checked = check
        .current_dir(&folder.0)
        .args(["check", "rules.cotl"])
        .ended();
    let said = String::from_utf8(checked.stdout).expect("UTF-8");
    assert!(
        said.contains("the place `run` mounts no event, and takes no rule"),
        "{said}"
    );
}

#[test]
fn a_source_that_has_an_event_of_this_name_keeps_it() {
    let folder = Folder::new("source");
    let host = folder.host(
        &["--lines", "file.changed", "--", "echo", "a line"],
        "on file.changed { out.print event.line }\n",
    );
    let output = { host }.ended();
    assert_eq!(String::from_utf8_lossy(&output.stdout), "a line\n");
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn what_changes_while_a_run_goes_on_is_not_lost() {
    let folder = Folder::new("held-up");
    folder.write("src/a.rs", "");
    let rules = r#"on file.changed "src/*.rs" {
  out.print join(event.paths, " ")
  proc.run ["sh", "-c", "until test -e go; do sleep 0.05; done"]
}
"#;
    let mut host = folder.starts(&[], rules);
    folder.write("src/a.rs", "a");
    assert_eq!(host.out.line(), "src/a.rs\n");
    // Two events of their own, or one where this test is not let in between.
    folder.write("src/b.rs", "b");
    std::thread::sleep(Duration::from_millis(300));
    folder.write("src/c.rs", "c");
    std::thread::sleep(Duration::from_millis(300));
    folder.write("go", "");
    let mut paths = host.out.line();
    if !paths.contains("src/c.rs") {
        paths.push_str(&host.out.line());
    }
    let mut paths: Vec<&str> = paths.split_whitespace().collect();
    paths.sort_unstable();
    assert_eq!(paths, ["src/b.rs", "src/c.rs"]);
    assert_eq!(host.ends(), Some(0));
}

#[test]
fn a_rule_that_writes_what_it_watches_is_named() {
    let folder = Folder::new("itself");
    folder.write("src/a.rs", "");
    let rules = r#"on file.changed "src/*.rs" {
  file.write "src/a.rs" text=text(event.time)
  wait 300ms
}
"#;
    let mut host = folder.starts(&[], rules);
    folder.write("src/a.rs", "a");
    let said = host.errors.line();
    let expected = "rules.cotl:1: five runs were set off by \"src/a.rs\", each by a change that came while the one before it went on: the rule may set itself off\n";
    assert_eq!(said, expected);
    assert_eq!(host.ends(), Some(0));
}

#[test]
fn a_play_says_of_an_event_that_it_is_joined() {
    let folder = Folder::new("joined-play");
    folder.write(
        "rules.cotl",
        "place serve\non file.changed \"src/*.rs\" {\n  out.print join(event.paths, \" \")\n  wait 5s\n}\n",
    );
    let events: Vec<String> = [(0, "a"), (1, "b"), (2, "a"), (3, "c")]
        .iter()
        .map(|(at, name)| {
            format!(
                r#"{{"at": "{at}s", "event": "file.changed", "asked": "src/*.rs", "fields": {{"paths": ["src/{name}.rs"]}}}}"#
            )
        })
        .collect();
    let events = events.join("\n") + "\n{\"at\": \"20s\"}\n";
    folder.write("events.jsonl", &events);
    let mut play = common::command(env!("CARGO_BIN_EXE_cotl"));
    play.args(["try", "rules.cotl", "--events", "events.jsonl", "--json"]);
    let output = play.current_dir(&folder.0).ended();
    let played = String::from_utf8(output.stdout).expect("UTF-8");
    let joined = played.lines().filter(|line| line.contains(r#""joined""#));
    assert_eq!(joined.count(), 3, "{played}");
    assert!(played.contains("src/b.rs src/a.rs src/c.rs"), "{played}");
}

#[test]
fn a_recording_has_the_paths_and_its_play_reads_no_file() {
    let folder = Folder::new("recorded");
    folder.write("src/a.rs", "");
    folder.write("Cargo.toml", "");
    let rules = r#"on file.changed "src/*.rs" { out.print f"code {join(event.paths, " ")}" }
on file.changed "src/*.rs", file.changed "Cargo.toml" { out.print f"all {join(event.paths, " ")}" }
"#;
    let mut host = folder.starts(&["--record", "played.jsonl"], rules);
    common::while_it_stands(host.host.id(), || {
        folder.write("src/a.rs", "a");
        folder.write("Cargo.toml", "a");
    });
    let mut said = [host.out.line(), host.out.line()];
    said.sort_unstable();
    assert_eq!(said, ["all Cargo.toml src/a.rs\n", "code src/a.rs\n"]);
    assert_eq!(host.ends(), Some(0));
    folder.remove("src/a.rs");
    let recording = fs::read_to_string(folder.0.join("played.jsonl")).expect("the recording");
    assert!(
        recording.contains(r#""asks": ["src/*.rs", "Cargo.toml"], "just": true"#),
        "{recording}"
    );
    let mut play = common::command(env!("CARGO_BIN_EXE_cotl"));
    play.args([
        "try",
        "--place",
        "serve",
        "--events",
        "played.jsonl",
        "rules.cotl",
    ]);
    let output = play.current_dir(&folder.0).ended();
    let played = String::from_utf8(output.stdout).expect("UTF-8");
    let prints: Vec<&str> = played
        .lines()
        .filter_map(|line| line.split_once("out.print ").map(|(_, said)| said))
        .collect();
    assert_eq!(
        prints,
        ["\"code src/a.rs\"", "\"all Cargo.toml src/a.rs\""],
        "{played}"
    );
}

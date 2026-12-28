//! `use "PATH" as NAME only [ … ]`: what a file takes from another reaches the facts and
//! the actions of the list, and no other.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::Instant;

use cotl_core::{Files, Finding, Host, Pack, Place, UseError, Used, load};

/// Files that one another use, each by its name.
struct Disk(BTreeMap<String, String>);

impl Files for Disk {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        let text = self.0.get(path).ok_or("there is none")?;
        Ok(Used {
            name: format!("/lib/{path}"),
            text: text.clone(),
        })
    }
}

fn host() -> Host {
    let place = r#"{"place": "run", "level": 3, "packs": ["file", "out", "proc", "var", "tick"]}"#;
    let text = r#"{"type": "object", "properties": {"text": {}}, "required": ["text"]}"#;
    let action = |name: &str| format!(r#"{{"name": "{name}", "main": "text", "params": {text}}}"#);
    let fact = |name: &str| format!(r#"{{"name": "{name}"}}"#);
    let pack = |name: &str, facts: &[&str], actions: &[&str], events: &str| {
        let facts: Vec<String> = facts.iter().map(|name| fact(name)).collect();
        let actions: Vec<String> = actions.iter().map(|name| action(name)).collect();
        let (facts, actions) = (facts.join(", "), actions.join(", "));
        let text = format!(
            r#"{{"pack": "{name}", "facts": [{facts}], "actions": [{actions}], "events": [{events}]}}"#
        );
        Pack::from_json(&text).unwrap_or_else(|error| panic!("{text}\n{error}"))
    };
    let packs = vec![
        pack("file", &["file.here", "file.there"], &["file.write"], ""),
        pack("out", &[], &["out.print", "out.note"], ""),
        pack("proc", &["proc.id"], &["proc.run"], ""),
        pack("var", &["var.*"], &[], ""),
        pack("tick", &[], &[], r#"{"name": "tick.now"}"#),
        pack("net", &["net.up"], &["net.get"], ""),
    ];
    Host::new(Place::from_json(place).expect("the place"), packs).expect("the host")
}

/// The findings of `a.cotl` with these files beside it, as `LINE:COLUMN CODE MESSAGE`,
/// and with ` | HINT` where there is one.
fn found(source: &str, files: &[(&str, &str)]) -> Vec<String> {
    findings(source, files)
        .iter()
        .map(|found| {
            let (line, column) = (found.start.line, found.start.column);
            let mut all = format!("{line}:{column} {} {}", found.code, found.message);
            if let Some(hint) = &found.hint {
                write!(all, " | {hint}").expect("a text takes it");
            }
            if !found.nearest.is_empty() {
                write!(all, " | near {}", found.nearest.join(", ")).expect("a text takes it");
            }
            all
        })
        .collect()
}

fn findings(source: &str, files: &[(&str, &str)]) -> Vec<Finding> {
    let files = files
        .iter()
        .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
        .collect();
    match load("a.cotl", source, &host(), &mut Disk(files)) {
        Ok(_) => Vec::new(),
        Err(findings) => findings,
    }
}

const LIB: &str = "\
let top = file.here
fn pure(a) = a + 1
fn read(a) = [a, file.there]
fn plain(a, b = proc.id) = a
fn family() = var.file
action say(x) {
  out.print x
}
action push(x) {
  _start x
}
action _start(x) {
  say x
  proc.run x
}
";

fn uses(only: &str, steps: &str) -> String {
    format!("use \"lib.cotl\" as lib {only}\naction main() {{\n  {steps}\n}}\n")
}

#[test]
fn what_is_taken_reaches_the_names_of_the_list_and_no_other() {
    for (only, steps) in [
        ("only []", "out.print lib.pure(1)"),
        ("only [\"out.print\"]", "lib.say 'a'"),
        ("only ['out.print']", "lib.say 'a'"),
        ("only [\"out.*\"]", "lib.say 'a'"),
        ("only [\"out.p*\"]", "lib.say 'a'"),
        ("only [\"*\"]", "lib.push 'a'; out.print lib.read(1)"),
        ("only [\"out.*\", \"proc.run\"]", "lib.push 'a'"),
        ("only [\"file.here\"]", "out.print lib.top"),
        ("only [\"file.*\"]", "out.print [lib.top, lib.read(1)]"),
        ("only [\"var.*\"]", "out.print lib.family()"),
        ("only [\"var.file\"]", "out.print lib.family()"),
        ("only [\"var.f*\"]", "out.print lib.family()"),
        // What the file uses itself is not held to the list.
        ("only []", "proc.run 1; out.print file.here"),
        ("", "lib.push 'a'; out.print lib.top"),
    ] {
        let source = uses(only, steps);
        assert_eq!(found(&source, &[("lib.cotl", LIB)]), [""; 0], "{source}");
    }
    for (only, steps, says) in [
        (
            "only []",
            "lib.say 'a'",
            "3:3 not_here `lib.say` reaches the action `out.print`, at lib.cotl:7, which the `only` of its file does not allow | `only [\"out.print\"]` allows all that it reaches",
        ),
        (
            "only [\"out.note\"]",
            "lib.push 'a'",
            "3:3 not_here `lib.push` reaches the action `proc.run`, at lib.cotl:14, which the `only` of its file does not allow | `only [\"out.note\", \"proc.run\", \"out.print\"]` allows all that it reaches",
        ),
        (
            "only ['out.*']",
            "out.print lib.top",
            "3:13 not_here `lib.top` reaches the fact `file.here`, at lib.cotl:1, which the `only` of its file does not allow | `only ['out.*', \"file.here\"]` allows all that it reaches",
        ),
        // The value after the `=` of a parameter counts, though this use gives it.
        (
            "only []",
            "out.print lib.plain(1, 2)",
            "3:13 not_here `lib.plain` reaches the fact `proc.id`, at lib.cotl:4, which the `only` of its file does not allow | `only [\"proc.id\"]` allows all that it reaches",
        ),
        (
            "only [\"var.name\"]",
            "out.print lib.family()",
            "3:13 not_here `lib.family` reaches the fact `var.file`, at lib.cotl:5, which the `only` of its file does not allow | `only [\"var.name\", \"var.file\"]` allows all that it reaches",
        ),
    ] {
        let source = uses(only, steps);
        assert_eq!(found(&source, &[("lib.cotl", LIB)]), [says], "{source}");
    }
}

#[test]
fn a_name_is_held_wherever_the_file_takes_it() {
    for (rest, at) in [
        ("let a = lib.top\n", "2:9"),
        ("fn f(a = lib.top) = a\n", "2:10"),
        ("fn f() = [lib.top]\n", "2:11"),
        ("fn f(xs) = sort(xs, by=x => [x, lib.top])\n", "2:33"),
        ("action a(b = lib.top) {\n}\n", "2:14"),
        (
            "action a() {\n  defer { out.print lib.top }\n  out.print 1\n}\n",
            "3:21",
        ),
        (
            "action a() {\n  lib.say 'a' each x in [lib.top]\n}\n",
            "3:26",
        ),
        ("example lib.top gives 1\n", "2:9"),
    ] {
        let source = format!("use \"lib.cotl\" as lib only [\"out.*\"]\n{rest}");
        let found = found(&source, &[("lib.cotl", LIB)]);
        assert_eq!(found.len(), 1, "{source}{found:#?}");
        assert!(
            found[0].starts_with(&format!("{at} not_here `lib.top` ")),
            "{source}{found:#?}"
        );
    }
}

#[test]
fn each_use_of_a_chain_holds_by_its_own_list() {
    let deep = "action push(x) {\n  proc.run x\n}\nlet here = file.here\n";
    let lib = |only: &str| {
        format!(
            "use \"deep.cotl\" as deep {only}\naction go(x) {{\n  deep.push x\n}}\nfn f() = deep.here\n"
        )
    };
    // Through a file that says nothing.
    let source = uses("only [\"file.*\"]", "lib.go 'a'; out.print lib.f()");
    let says = "3:3 not_here `lib.go` reaches the action `proc.run`, at deep.cotl:2, which the `only` of its file does not allow | `only [\"file.*\", \"proc.run\"]` allows all that it reaches";
    assert_eq!(
        found(&source, &[("lib.cotl", &lib("")), ("deep.cotl", deep)]),
        [says]
    );
    // A file in between allows it, and this one does not.
    let between = lib("only [\"proc.run\", \"file.here\"]");
    assert_eq!(
        found(&source, &[("lib.cotl", &between), ("deep.cotl", deep)]),
        [says]
    );
    // This one allows it, and the file in between does not: that file has an error.
    let source = uses("only [\"*\"]", "lib.go 'a'");
    let between = lib("only [\"file.*\"]");
    let found_there = found(&source, &[("lib.cotl", &between), ("deep.cotl", deep)]);
    assert_eq!(found_there.len(), 1, "{found_there:#?}");
    assert!(
        found_there[0].starts_with("1:5 not_here the file `lib.cotl` has an error, at 3:3: `deep.push` reaches the action `proc.run`, at deep.cotl:2, "),
        "{found_there:#?}"
    );
    // Two names for one file have two lists.
    let source = "use \"deep.cotl\" as a only [\"proc.*\"]\nuse \"deep.cotl\" as b only [\"file.*\"]\naction main() {\n  a.push 'a'\n  out.print b.here\n  b.push 'a'\n  out.print a.here\n}\n";
    let two = found(source, &[("deep.cotl", deep)]);
    let at: Vec<&str> = two.iter().map(|found| &found[..18]).collect();
    assert_eq!(at, ["6:3 not_here `b.pu", "7:13 not_here `a.h"]);
}

/// Lists that allow one name in two ways, in one pass: by the name, and by a beginning.
#[test]
fn each_list_has_its_own_names_and_beginnings() {
    let source = "use \"lib.cotl\" as a only [\"file.here\"]\nuse \"lib.cotl\" as b only [\"file.*\"]\nuse \"lib.cotl\" as c only [\"file.there\"]\naction main() {\n  out.print [a.top, b.top, c.top]\n}\n";
    let found = found(source, &[("lib.cotl", LIB)]);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].starts_with("5:28 not_here `c.top` "), "{found:#?}");
}

#[test]
fn what_reaches_itself_is_followed_once() {
    let lib = "\
action one(n: int) {
  if n > 0 {
    two n - 1
  }
}
action two(n: int) {
  one n
  three n
}
action three(n: int) {
  two n
  proc.run n
}
";
    for name in ["one", "two", "three"] {
        let source = uses("only [\"out.*\"]", &format!("lib.{name} 1"));
        let found = found(&source, &[("lib.cotl", lib)]);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(
            found[0].contains("the action `proc.run`, at lib.cotl:12,"),
            "{found:#?}"
        );
    }
}

#[test]
fn an_element_is_something_at_the_place() {
    for (only, says) in [
        (
            "only [\"file.her\"]",
            "1:29 not_here no fact and no action of the place is `file.her` | near file.here",
        ),
        (
            "only [\"fil.*\"]",
            "1:29 not_here no fact and no action of the place fits `fil.*` | near file.*",
        ),
        (
            "only [\"out.x*\"]",
            "1:29 not_here no fact and no action of the place fits `out.x*`",
        ),
        (
            "only [\"*.print\"]",
            "1:29 not_here no fact and no action of the place is `*.print`",
        ),
        (
            "only [\"\"]",
            "1:29 not_here no fact and no action of the place is ``",
        ),
        (
            "only [\"var\"]",
            "1:29 not_here no fact and no action of the place is `var`",
        ),
        (
            "only [\"var.a.b\"]",
            "1:29 not_here no fact and no action of the place is `var.a.b`",
        ),
        (
            "only [\"len\"]",
            "1:29 not_here no fact and no action of the place is `len`",
        ),
        (
            "only [\"net.get\"]",
            "1:29 not_here the place `run` does not mount `net.get`",
        ),
        (
            "only [\"net.*\"]",
            "1:29 not_here no fact and no action of the place fits `net.*`",
        ),
        (
            "only [\"tick.now\"]",
            "1:29 not_here `tick.now` is an event, and `only` names facts and actions | a used file gives no rule, so nothing is reached through it by an event",
        ),
        (
            "only [\"out.*\", \"tick.*\"]",
            "1:38 not_here no fact and no action of the place fits `tick.*`",
        ),
    ] {
        let source = uses(only, "lib.pure 1").replace("lib.pure 1", "out.print lib.pure(1)");
        let found = found(&source, &[("lib.cotl", LIB)]);
        let found: Vec<&str> = found.iter().map(String::as_str).collect();
        assert_eq!(found.len(), 1, "{source}{found:#?}");
        assert!(found[0].starts_with(says), "{source}{found:#?}");
    }
}

#[test]
fn the_list_is_written_after_the_name_on_its_line() {
    const HINT: &str = "`use \"lib/NAME.cotl\" as NAME only [\"file.read\", \"out.*\"]`";
    for (only, says) in [
        (
            "only",
            format!(
                "1:23 syntax `only` takes the list of what may be used through the file | {HINT}"
            ),
        ),
        (
            "only \"out.*\"",
            format!(
                "1:23 syntax `only` takes the list of what may be used through the file | {HINT}"
            ),
        ),
        (
            "only [out.print]",
            format!(
                "1:29 syntax `out` where the name of a fact or of an action was expected, in quotes | {HINT}"
            ),
        ),
        ("only [f\"out.*\"]", String::from("1:29 syntax ")),
        ("only [\"out.*\" \"file.*\"]", String::from("1:37 syntax ")),
        ("only [,]", String::from("1:29 syntax ")),
        ("only [\"out.*\"] only []", String::from("1:38 syntax ")),
        ("maybe [\"out.*\"]", String::from("1:23 syntax ")),
    ] {
        let source = uses(only, "lib.say 'a'");
        let found = found(&source, &[("lib.cotl", LIB)]);
        assert!(
            !found.is_empty() && found[0].starts_with(&says),
            "{source}{found:#?}"
        );
    }
    // A comma after the last is taken away on the line of the bracket, as in every list.
    let source = uses("only [\"out.*\",]", "lib.say 'a'");
    let findings = findings(&source, &[("lib.cotl", LIB)]);
    assert_eq!(findings.len(), 1, "{findings:#?}");
    let mended = findings[0].fixed(&source).expect("a fix");
    assert_eq!(mended, uses("only [\"out.*\"]", "lib.say 'a'"));
    // The list goes over lines as every list does, and `only` is a name elsewhere.
    let source = "use \"lib.cotl\" as only only [\n  \"out.*\", # to say it\n  \"file.*\"\n]\nlet a = 1\naction main(only: int = 1) {\n  out.print only\n}\n";
    assert_eq!(found(source, &[("lib.cotl", LIB)]), [""; 0]);
    let source = "use \"lib.cotl\" as lib\nlet only = 'a'\naction main() {\n  lib.say only\n}\n";
    assert_eq!(found(source, &[("lib.cotl", LIB)]), [""; 0]);
}

#[test]
fn a_hint_of_many_names_puts_those_of_a_pack_together() {
    let mut lib = String::from("action go() {\n  proc.run 1\n");
    for at in 0..40 {
        writeln!(lib, "  out.print var.a{at}").expect("a text takes it");
    }
    lib.push_str("}\n");
    let found = found(&uses("only []", "lib.go"), &[("lib.cotl", &lib)]);
    assert_eq!(found.len(), 1);
    let hint = "| `only [\"proc.*\", \"out.*\", \"var.*\"]` allows all that it reaches";
    assert!(found[0].ends_with(hint), "{found:#?}");
}

/// Neither a long chain, nor many names, nor many lists make the work more than the
/// passes over the text: each of these takes a small part of a second where every pair
/// would take minutes.
#[test]
fn the_work_is_that_of_the_text() {
    // Six thousand functions in a chain, each with a name of its own.
    let mut chain = String::from("fn f0(x) = var.a0\n");
    for at in 1..6_000 {
        writeln!(chain, "fn f{at}(x) = [f{}(x), var.a{at}]", at - 1).expect("a text takes it");
    }
    chain.push_str("action go(x) {\n  proc.run x\n}\n");
    // Two hundred lists for it, of names and of beginnings of one another, and what is
    // taken by each.
    let mut source = String::new();
    for at in 0..200 {
        writeln!(
            source,
            "use \"chain.cotl\" as u{at} only [\"var.*\", \"var.a{at}*\", \"var.a{at}\"]"
        )
        .expect("a text takes it");
    }
    source.push_str("action main() {\n");
    for at in 0..200 {
        writeln!(source, "  out.print u{at}.f5999(1)").expect("a text takes it");
    }
    source.push_str("}\n");
    let began = Instant::now();
    assert_eq!(found(&source, &[("chain.cotl", &chain)]), [""; 0]);
    // A hundred findings, each of which looks through the chain once.
    let refused = source.replace("\"var.*\", ", "");
    assert_eq!(found(&refused, &[("chain.cotl", &chain)]).len(), 100);
    let took = began.elapsed();
    assert!(took.as_secs() < 40, "{took:?}");
}

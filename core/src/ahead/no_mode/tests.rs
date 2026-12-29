use std::cell::Cell;

use crate::tools::{with_program, with_source};
use crate::{Files, Host, Pack, Place, UseError, Used, check_file};

thread_local! {
    /// How many steps this thread has read to see where a rule may wait.
    pub(super) static READ: Cell<usize> = const { Cell::new(0) };
}

const PACK: &str = r#"{"pack": "p",
  "actions": [
    {"name": "door.ask", "gives": {"type": "string"}},
    {"name": "door.note", "main": "text", "waits": false,
     "params": {"type": "object", "properties": {"text": {}}, "required": ["text"]}},
    {"name": "door.look", "waits": true}
  ],
  "events": [
    {"name": "asked", "answers": [{"name": "deny"}, {"name": "allow"}]},
    {"name": "came"}
  ],
  "facts": [
    {"name": "door.open", "type": {"type": "boolean"}},
    {"name": "door.people", "type": {"type": "string"}, "stream": true}
  ]}"#;

/// A file that is used: actions that wait and actions that do not.
const LIB: &str = "action ask() {
  door.ask as said
  return said
}
action note() {
  door.note \"x\"
}
action deep() {
  _deeper
}
action _deeper() {
  if door.open { ask } else { note }
}
";

struct Library;

impl Files for Library {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Ok(Used {
            name: path.to_owned(),
            text: LIB.to_owned(),
        })
    }
}

const PLACE: &str = r#"{"place": "p", "level": 3, "packs": ["p"], "keeps": true, "parallel": 8}"#;

fn host() -> Host {
    let pack = Pack::from_json(PACK).unwrap();
    // The author of the pack is not told that `waits` is no field.
    assert_eq!(pack.not_read(), []);
    let packs = vec![pack];
    Host::new(Place::from_json(PLACE).unwrap(), packs).unwrap()
}

/// Where the rule may wait by the warning, `None` where it is not warned of: the word that
/// the message names. The rule is the last of the file, after some actions.
fn told(host: &Host, rule: &str) -> Option<String> {
    let source = format!(
        "use \"lib.cotl\" as lib
action _waits() {{
  wait 1s
}}
action _notes() {{
  door.note \"x\"
}}
action _one(n: int) {{
  if n > 1 {{ _other n }}
}}
action _other(n: int) {{
  if n > 2 {{ _one n }} else {{ _waits }}
}}
action _round(n: int) {{
  if n > 2 {{ _again n }}
}}
action _again(n: int) {{
  if n > 1 {{ _round n }}
  _notes
}}
{rule}
"
    );
    // The rules here have a `;` where a line ends.
    let source = source.replace("; ", "\n");
    let found = check_file("main.cotl", &source, host, &mut Library);
    let codes: Vec<&str> = found.iter().map(|found| found.code.as_str()).collect();
    match codes.as_slice() {
        [] => None,
        ["no_mode"] => {
            // It stands at the head, up to the last event.
            let (from, to) = found[0].bytes;
            let head = &source[from as usize..to as usize];
            assert!(rule.starts_with(head) && head.contains("asked"), "{head}");
            let said = found[0].message.split('`').nth(1).expect("a place");
            Some(said.to_owned())
        }
        _ => panic!("{rule}: {found:?}"),
    }
}

#[test]
fn a_rule_that_answers_and_may_wait_is_told() {
    let host = host();
    for (rule, place) in [
        ("on asked { door.ask; return deny() }", "door.ask"),
        ("on asked { door.look; return deny() }", "door.look"),
        ("on asked { wait 1s; return deny() }", "wait"),
        // The first of them is named.
        ("on asked { wait 1s; door.ask; return deny() }", "wait"),
        (
            "on asked { wait until door.open up to 1s else { return deny() } }",
            "wait until",
        ),
        (
            "on asked { for one in door.people { door.note one }; return deny() }",
            "door.people",
        ),
        ("on asked held 1m when door.open { return deny() }", "held"),
        (
            "on asked every 1m when door.open { door.note \"x\" }",
            "every",
        ),
        ("on asked held 1m when door.open => deny()", "held"),
        // One of its events is a question.
        ("on came, asked { door.ask }", "door.ask"),
        ("on asked, came when door.open { door.ask }", "door.ask"),
        // The branch that answers waits for nothing, and is not reached for another event.
        (
            "on asked { if door.open { return deny() }; door.note \"x\"; door.ask; return allow() }",
            "door.ask",
        ),
        (
            "on asked { if door.open { door.ask } else { return deny() } }",
            "door.ask",
        ),
        ("on asked { defer { door.ask }; return deny() }", "door.ask"),
        (
            "on asked { door.note \"x\" else { door.look }; return deny() }",
            "door.look",
        ),
        // In an action that it uses, through others and through a file.
        ("on asked { _waits; return deny() }", "_waits"),
        ("on asked { _notes; _one 3; return deny() }", "_one"),
        ("on asked { lib.ask; return deny() }", "ask"),
        ("on asked { lib.note; lib.deep; return deny() }", "deep"),
        (
            "on asked { _notes retry 2 wait 1s; return deny() }",
            "retry",
        ),
    ] {
        assert_eq!(told(&host, rule).as_deref(), Some(place), "{rule}");
        // One that says what is to be done with another event is right.
        for mode in ["single", "parallel 64", "restart", "queue 3"] {
            let words = rule.split_once([' ']).unwrap().1;
            let at = ["held", "every", "when", "{", "=>"]
                .iter()
                .filter_map(|word| words.find(word))
                .min()
                .unwrap();
            let named = format!("on {}mode {mode} {}", &words[..at], &words[at..]);
            assert_eq!(told(&host, &named), None, "{named}");
        }
    }
}

#[test]
fn a_rule_that_cannot_wait_or_that_nobody_asks_is_not_told() {
    let host = host();
    for rule in [
        "on asked => deny()",
        "on asked when door.open => deny()",
        "on asked { door.note \"x\"; return deny() }",
        "on asked { defer { door.note \"x\" }; if door.open { return deny() } }",
        "on asked { for one in [1, 2] { door.note one }; return deny() }",
        "on asked { _notes; return deny() }",
        "on asked { _notes retry 2; return deny() }",
        "on asked { lib.note; return deny() }",
        // Two actions that use one another, and that wait for nothing.
        "on asked { _round 3; return deny() }",
        // Nobody waits for an answer.
        "on came { door.ask }",
        "on came held 1m when door.open { door.ask }",
    ] {
        assert_eq!(told(&host, rule), None, "{rule}");
    }
}

/// What a program or a source does is asked for over a pipe: what its pack says of `waits`
/// does not hold there.
#[test]
fn an_action_of_a_source_or_of_a_program_waits_whatever_its_pack_says() {
    let place = || Place::from_json(r#"{"place": "p", "level": 3, "packs": []}"#).unwrap();
    let pack = Pack::from_json(PACK).unwrap();
    let rule = "on asked {\n  door.note \"x\"\n  return deny()\n}\n";
    let codes = |host: &Host| -> Vec<&'static str> {
        let found = check_file("main.cotl", rule, host, &mut Library);
        found.iter().map(|found| found.code.as_str()).collect()
    };
    let as_source = Host::new(with_source(place(), &pack), vec![pack.clone()]).unwrap();
    assert_eq!(codes(&as_source), ["no_mode"]);
    // The events are of one pack, and the action of another, which a program does.
    let events = PACK.replace("\"pack\": \"p\"", "\"pack\": \"q\"");
    let events = Pack::from_json(&events.replace("door.", "gate.")).unwrap();
    let of_program = with_program(with_source(place(), &events), &pack);
    let of_program = Host::new(of_program, vec![pack.clone(), events.clone()]).unwrap();
    assert_eq!(codes(&of_program), ["no_mode"]);
    // Where the host does it itself, the word of the pack holds, and it is described.
    let own = Host::new(Place::from_json(PLACE).unwrap(), vec![pack]).unwrap();
    assert_eq!(codes(&own), [""; 0]);
    let line = |host: &Host| {
        let lines = host.told_json(crate::Entry::Action, Some("door.note"));
        lines.join("\n")
    };
    assert!(line(&own).contains("\"waits\": false"), "{}", line(&own));
    for host in [&as_source, &of_program] {
        assert!(!line(host).contains("waits"), "{}", line(host));
    }
    let described = |host: &Host| host.described().join("\n");
    assert!(described(&own).contains("waits: no"));
    assert!(!described(&as_source).contains("waits: no"));
}

/// Many rules that use many actions, each of which uses the next: each is read once. With
/// each rule following its actions by itself, these would read some eight million steps.
#[test]
fn many_rules_share_the_actions_that_they_use() {
    use std::fmt::Write as _;
    let host = host();
    for (last, is_told) in [("door.ask", true), ("door.note \"x\"", false)] {
        let mut source = String::new();
        for at in 0..4000 {
            writeln!(source, "action _a{at}() {{ _a{} }}", at + 1).unwrap();
        }
        writeln!(source, "action _a4000() {{ {last} }}").unwrap();
        for at in 0..4000 {
            writeln!(source, "on asked {{ _a{at} }}").unwrap();
        }
        READ.set(0);
        let found = check_file("main.cotl", &source, &host, &mut Library);
        let read = READ.get();
        assert!((8_000..30_000).contains(&read), "{last}: {read} steps");
        let of_mode = found.iter().filter(|one| one.code.as_str() == "no_mode");
        assert_eq!(of_mode.count() > 0, is_told, "{last}: {:?}", found.first());
    }
}

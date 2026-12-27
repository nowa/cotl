//! What differs between the lists of two files (RFC 0017, "A list that was approved").
//! The command `cotl effects --since` compares by the same rules, and holds what is
//! printed; here it is what a program is given.

use cotl_core::{Files, Host, Listed, Pack, Place, Since, UseError, Used, changes, load};

/// The files that are used, by their names.
struct Beside(&'static [(&'static str, &'static str)]);

impl Files for Beside {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        let found = self.0.iter().find(|(name, _)| *name == path);
        let (_, text) = found.ok_or("it is not there")?;
        Ok(Used {
            name: path.to_owned(),
            text: (*text).to_owned(),
        })
    }
}

const PACK: &str = r#"{"pack": "p",
    "facts": [{"name": "setting", "effect": ["reads"], "kind": "text",
        "params": {"type": "object", "properties": {"of": {"type": "string"}}, "required": ["of"]}}],
    "actions": [
        {"name": "ask", "main": "of", "effect": ["reads"],
         "params": {"type": "object", "properties": {"of": {"type": "string"}}, "required": ["of"]}},
        {"name": "put", "main": "into", "effect": ["writes"],
         "params": {"type": "object", "properties": {"into": {}, "more": {}}, "required": ["into"]}},
        {"name": "say", "main": "text", "effect": [],
         "params": {"type": "object", "properties": {"text": {}}, "required": ["text"]}}],
    "events": [{"name": "tick"}]}"#;

fn host(pack: &str) -> Host {
    let place = r#"{"place": "it", "level": 2, "units": 100000, "calls": 100, "packs": ["p"], "keeps": true}"#;
    let pack = Pack::from_json(pack).expect("the pack");
    Host::new(Place::from_json(place).expect("the place"), vec![pack]).expect("the host")
}

/// The list of a file that is shown under a name.
fn list_of(shown: &str, source: &str, used: &'static [(&str, &str)], host: &Host) -> Vec<Listed> {
    let loaded = load("known.cotl", source, host, &mut Beside(used))
        .unwrap_or_else(|findings| panic!("{source}\n{findings:#?}"));
    loaded.listed(host, shown).expect("a list")
}

/// What differs, a line for each: `+ put in main`, and of a use with other answers the
/// ways by which they come.
fn said(before: &[Listed], now: &[Listed]) -> (Vec<String>, usize) {
    let changes = changes(before, now);
    let mark = |since: Since| match since {
        Since::Gone => '-',
        Since::Added => '+',
        _ => '~',
    };
    let mut lines = Vec::new();
    for change in &changes.uses {
        let effect = &change.listed.effect;
        let mut line = format!(
            "{} {} in {}",
            mark(change.since),
            effect.name,
            effect.within
        );
        for others in &change.others {
            let word = if others.decides { "by" } else { "from" };
            let sources: Vec<&str> = others.sources.iter().map(|of| &*of.said).collect();
            let argument = others.argument.unwrap_or("the use");
            line.push_str(&format!("; {argument} {word} {}", sources.join(", ")));
        }
        lines.push(line);
    }
    for change in &changes.fails {
        let sources: Vec<&str> = change.sources.iter().map(|of| &*of.said).collect();
        let (within, mark) = (&change.listed.within, mark(change.since));
        lines.push(format!("{mark} fails {within} by {}", sources.join(", ")));
    }
    assert_eq!(changes.is_empty(), lines.is_empty());
    (lines, changes.same)
}

/// The same of two texts of one file.
fn since(before: &str, now: &str) -> (Vec<String>, usize) {
    let host = host(PACK);
    let list = |source| list_of("it.cotl", source, &[], &host);
    said(&list(before), &list(now))
}

#[test]
fn what_a_file_does_as_before_is_the_same_wherever_it_stands() {
    let before = "action main(a) {\n  ask \"x\" as got\n  put got more=a\n}\n";
    let now = "# Says more.\n\naction main(a) {\n  # Asks first.\n  ask \"x\" as got\n  let b = got\n  put b more=a\n}\n";
    assert_eq!(since(before, now), (vec![], 2));
    // An action without a use is in no list, and what makes it fail is not either.
    let with = format!("{now}action other(a) {{\n  if a == 1 {{ fail \"no\" }}\n}}\n");
    assert_eq!(since(before, &with), (vec![], 2));
    assert_eq!(since(&with, before), (vec![], 2));
}

#[test]
fn a_use_of_which_any_part_is_another_is_one_that_is_gone_and_one_that_is_added() {
    let before = "action main(a) {\n  put 1 more=a\n}\n";
    let lines = |now| since(before, now).0;
    let both = ["- put in main", "+ put in main"];
    // What is written, what it comes from, what decides it, how often, and when.
    assert_eq!(lines("action main(a) {\n  put 2 more=a\n}\n"), both);
    assert_eq!(lines("action main(a) {\n  put 1 more=[a]\n}\n"), both);
    assert_eq!(
        lines("action main(a) {\n  put 1 more=setting(\"x\")\n}\n"),
        [
            "- put in main",
            "+ setting in main",
            "+ put in main",
            "+ fails main by setting(\"x\")",
        ]
    );
    assert_eq!(
        lines("action main(a) {\n  if a == 1 { put 1 more=a }\n}\n"),
        [both[0], both[1], "+ fails main by the argument a"]
    );
    assert_eq!(
        lines("action main(a) {\n  for x in range(3) { put 1 more=a }\n}\n"),
        both
    );
    assert_eq!(
        lines("action main(a) {\n  defer { put 1 more=a }\n}\n"),
        both
    );
    // Another field of an answer.
    let of =
        |field: &str| format!("action main(a) {{\n  ask \"it\" as x\n  put 1 more=x.{field}\n}}\n");
    assert_eq!(since(&of("a.b"), &of("a.b")), (vec![], 2));
    assert_eq!(since(&of("a.b"), &of("a.c")).0[..2], both);
    // The name of an action is that of a caller.
    assert_eq!(
        lines("action other(a) {\n  put 1 more=a\n}\n"),
        ["- put in main", "+ put in other"]
    );
    // The same use twice is two.
    assert_eq!(
        since(
            before,
            "action main(a) {\n  put 1 more=a\n  put 1 more=a\n}\n"
        ),
        (vec!["+ put in main".to_owned()], 1)
    );
}

#[test]
fn an_answer_of_another_use_is_told_with_where_it_stands() {
    let of = |first: &str, second: &str| {
        format!(
            "action main(a) {{\n  ask \"{first}\" as x\n  ask \"{second}\" as y\n  put 1 more=[x]\n  \
             if y == \"\" {{ put 2 more=a }}\n}}\n"
        )
    };
    let (lines, same) = since(&of("one", "two"), &of("two", "one"));
    assert_eq!(
        lines,
        [
            "~ put in main; more from the answer of ask (line 2)",
            "~ put in main; the use by the answer of ask (line 3)",
        ]
    );
    // Neither of the two that ask is decided by the other, and each is there still.
    assert_eq!(same, 2);
    // The use is that of the list as it is now, and one that is gone is of the kept one.
    let host = host(PACK);
    let list = |source: &str| list_of("it.cotl", source, &[], &host);
    let before = list(&of("one", "two"));
    let now = list(&format!("# Two answers.\n{}", of("two", "one")));
    let at = |before: &[Listed], now: &[Listed]| -> Vec<u32> {
        let changes = changes(before, now);
        let uses = changes.uses.iter();
        uses.map(|change| change.listed.effect.line).collect()
    };
    assert_eq!(at(&before, &now), [5, 6]);
    assert_eq!(at(&now, &before), [4, 5]);
    assert_eq!(at(&before, &[]), [2, 3, 4, 5]);
}

#[test]
fn what_makes_an_action_or_a_rule_fail_is_told() {
    let of = |what: &str| {
        format!(
            "on tick {{\n  put 1\n}}\naction main(a) {{\n  put 1\n  if {what} {{ fail \"no\" }}\n}}\n"
        )
    };
    let (lines, same) = since(&of("a == 1"), &of("setting(\"x\") == \"\""));
    assert_eq!(
        lines,
        [
            "+ setting in main",
            "- fails main by the argument a",
            "+ fails main by setting(\"x\")",
        ]
    );
    assert_eq!(same, 2);
    // The failure of a use that is told itself is not told once more.
    let more = of("a == 1").replace("  if a", "  put 3\n  if a");
    assert_eq!(since(&of("a == 1"), &more).0, ["+ put in main"]);
}

#[test]
fn the_file_itself_may_have_another_name_and_a_used_one_has_the_same() {
    const KEEPS: &str =
        "keep seen = 0\n\naction count() {\n  set seen = seen + 1\n  return seen\n}\n";
    let host = host(PACK);
    let own = "keep n = 0\n\naction main() {\n  set n = n + 1\n  put n\n}\n";
    let [before, now] = ["approved.cotl", "new.cotl"].map(|shown| list_of(shown, own, &[], &host));
    assert_eq!(said(&before, &now), (vec![], 1));
    // Two kept values of one name, each in a file of its own.
    let of = |name: &str| {
        format!("use \"{name}\" as lib\n\naction main() {{\n  lib.count as n\n  put n\n}}\n")
    };
    let used: &[(&str, &str)] = &[("a.cotl", KEEPS), ("b.cotl", KEEPS)];
    let [a, b] = ["a.cotl", "b.cotl"].map(|name| list_of("it.cotl", &of(name), used, &host));
    assert_eq!(said(&a, &a), (vec![], 1));
    assert_eq!(said(&a, &b).0, ["- put in main", "+ put in main"]);
}

#[test]
fn what_changed_in_a_pack_is_told_where_each_file_is_read_with_its_own() {
    let source = "action main(a) {\n  put 1 more=a\n  say a\n}\n";
    let starts = PACK.replace("[\"writes\"]", "[\"starts\"]");
    let (old, new) = (host(PACK), host(&starts));
    let list = |host| list_of("it.cotl", source, &[], host);
    assert_eq!(said(&list(&new), &list(&new)), (vec![], 1));
    assert_eq!(
        said(&list(&old), &list(&new)).0,
        ["- put in main", "+ put in main"]
    );
    // One that had no effect, and has one now. What makes it fail was named beside it, and
    // is a source of it now.
    let says = PACK.replace(
        "\"main\": \"text\", \"effect\": [],",
        "\"main\": \"text\", \"effect\": [\"prints\"],",
    );
    assert_eq!(
        said(&list(&old), &list(&host(&says))).0,
        [
            "+ say in main",
            "- fails main by the answer of say (line 3), the argument a",
        ]
    );
}

#[test]
fn what_differs_stands_in_the_order_of_the_later_file() {
    let of = |names: &[&str]| -> String {
        let one = |name: &&str| format!("action {name}() {{\n  put \"{name}\"\n}}\n");
        names.iter().map(one).collect()
    };
    let lines = |before: &[&str], now: &[&str]| since(&of(before), &of(now));
    assert_eq!(lines(&["a", "b", "c"], &["c", "b", "a"]), (vec![], 3));
    // One that is gone stands behind the one that it stood behind.
    assert_eq!(
        lines(&["w", "a", "x", "b"], &["n", "b", "a", "z"]).0,
        ["- put in w", "+ put in n", "- put in x", "+ put in z",]
    );
}

#[test]
fn what_makes_each_of_the_rules_of_one_head_fail_is_compared() {
    let first = "on tick {\n  put 1 more=setting(\"a\")\n}\n";
    let (with, without) = (
        "on tick {\n  put 2\n  say 3\n}\n",
        "on tick {\n  put 2\n}\n",
    );
    let (with, without) = (format!("{first}{with}"), format!("{first}{without}"));
    let more = "fails on tick by the answer of say (line 6)";
    assert_eq!(since(&with, &without), (vec![format!("- {more}")], 3));
    assert_eq!(since(&without, &with), (vec![format!("+ {more}")], 3));
}

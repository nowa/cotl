use crate::{Code, Files, Finding, Host, Pack, Place, UseError, Used, check_file};

const PACK: &str = r#"{"pack": "p",
  "facts": [
    {"name": "cwd", "type": {"type": "string"}},
    {"name": "size", "type": {"type": "integer"}},
    {"name": "load", "type": {"type": "number"}},
    {"name": "busy", "type": {"type": "boolean"}},
    {"name": "since", "type": {"type": "string", "format": "date-time"}},
    {"name": "maybe", "type": {"type": ["string", "null"]}},
    {"name": "unsaid"},
    {"name": "level", "type": {"enum": [1, 2, 3]}},
    {"name": "shape", "type": {"const": "round"}},
    {"name": "mood", "type": {"enum": ["good", "bad", null]}},
    {"name": "file.stat", "type": {"type": "object", "required": ["kind", "size"], "properties": {
       "kind": {"enum": ["file", "dir", "link"]}, "size": {"type": "integer"},
       "to": {"type": "string"}, "link": {"enum": ["hard", "soft", null]}}},
     "params": {"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}},
    {"name": "walk", "type": {"type": "array", "items": {"type": "object", "required": ["kind"],
       "properties": {"kind": {"enum": ["file", "dir", "link"]}, "name": {"type": "string"}}}}},
    {"name": "tags", "type": {"type": "array", "items": {"enum": ["a", "b"]}}},
    {"name": "either", "type": {"type": ["string", "array"], "items": {"enum": ["a", "b"]}}},
    {"name": "lines", "stream": true, "type": {"enum": ["on", "off"]}}
  ],
  "actions": [
    {"name": "say", "main": "text",
     "params": {"type": "object", "properties": {"text": {"type": "string"}}}},
    {"name": "ask", "main": "text",
     "params": {"type": "object", "properties": {"text": {"type": "string"}}},
     "gives": {"type": "object", "required": ["how"], "properties": {"how": {"enum": ["yes", "no"]}}}}
  ],
  "events": [
    {"name": "came", "fields": {"type": "object", "required": ["how"], "properties": {
      "how": {"enum": ["in", "out"]}, "n": {"type": "integer"}}}},
    {"name": "left", "fields": {"type": "object", "properties": {
      "how": {"enum": ["in", "out"]}, "n": {"type": "string"}}}}
  ]
}"#;

struct Lib;

impl Files for Lib {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Ok(Used {
            name: path.to_owned(),
            text: "let here = file.stat(\".\")\nfn kind_of(p) = file.stat(p).kind\n".to_owned(),
        })
    }
}

fn findings(source: &str) -> Vec<Finding> {
    let place = r#"{"place": "p", "level": 3, "packs": ["p"], "keeps": true}"#;
    let packs = vec![Pack::from_json(PACK).expect("the pack")];
    let host = Host::new(Place::from_json(place).expect("the place"), packs).expect("the host");
    check_file("main.cotl", source, &host, &mut Lib)
}

/// What is told of a source, each as its place and its message. Everything is a warning.
fn told(source: &str) -> Vec<String> {
    let all = findings(source).into_iter().map(|finding| {
        assert_eq!(finding.code, Code::NeverEqual, "{source}: {finding:?}");
        assert_eq!(finding.level, crate::Level::Warning);
        let at = finding.start;
        format!("{}:{} {}", at.line, at.column, finding.message)
    });
    all.collect()
}

/// What is told of a value, which stands after `let a = `.
fn of(value: &str) -> Vec<String> {
    told(&format!("let a = {value}\n"))
}

#[track_caller]
fn tells(value: &str, messages: &[&str]) {
    assert_eq!(of(value), messages, "{value}");
}

#[track_caller]
fn quiet(values: &[&str]) {
    for value in values {
        assert_eq!(of(value), [""; 0], "{value}");
    }
}

const KINDS: &str = r#"the other side is "file", "dir" or "link""#;

#[test]
fn a_value_that_the_type_does_not_name_is_told() {
    tells(
        r#"file.stat("x").kind == "folder""#,
        &[&format!("1:32 `==` never holds here: {KINDS}")],
    );
    tells(
        r#"file.stat("x").kind != "folder""#,
        &[&format!("1:32 `!=` always holds here: {KINDS}")],
    );
    // On either side, and of numbers and one value alone.
    tells(
        r#""folder" == file.stat("x").kind"#,
        &[&format!("1:9 `==` never holds here: {KINDS}")],
    );
    tells(
        "level == 4",
        &["1:18 `==` never holds here: the other side is 1, 2 or 3"],
    );
    tells(
        "level == -1",
        &["1:18 `==` never holds here: the other side is 1, 2 or 3"],
    );
    tells(
        "shape == \"square\"",
        &["1:18 `==` never holds here: the other side is \"round\""],
    );
    // The names that `kind` gives.
    tells(
        r#"kind(unsaid) == "string""#,
        &[
            r#"1:25 `==` never holds here: the other side is "none", "bool", "int", "num", "duration", "time", "text", "bytes", "list" or "record""#,
        ],
    );
    quiet(&[
        r#"file.stat("x").kind == "dir""#,
        "level == 2.0",
        "shape == \"round\"",
        r#"kind(unsaid) == "text""#,
        r#"file.stat("x").link == none"#,
        r#"file.stat("x").link == "soft""#,
        // What is computed is no value that is written.
        r#"file.stat("x").kind == lower("FOLDER")"#,
        r#"file.stat("x").kind == cwd"#,
        "\"a\" == \"b\"",
        "1 == \"b\"",
    ]);
}

#[test]
fn a_value_of_a_kind_that_the_type_has_not_is_told() {
    tells(
        "size == \"3\"",
        &["1:17 `==` never holds here: the other side is an int, and this is a text"],
    );
    tells(
        "size == 3.5",
        &["1:17 `==` never holds here: the other side is an int, and this is a num"],
    );
    tells(
        "cwd == 3",
        &["1:16 `==` never holds here: the other side is a time or a text, and this is an int"],
    );
    tells(
        "busy == \"true\"",
        &["1:17 `==` never holds here: the other side is a bool, and this is a text"],
    );
    tells(
        "since == \"2026-01-01\"",
        &["1:18 `==` never holds here: the other side is a time, and this is a text"],
    );
    quiet(&[
        "size == 3.0",
        "size == 3",
        "load == 3",
        "load == 3.5",
        "load == 3s",
        "cwd == \"3\"",
        "busy == true",
        "maybe == \"x\"",
        "unsaid == 3",
        "file.stat(\"x\").other == 3",
    ]);
}

/// `find` looks for an element as `in` does, and is told of in the same way.
#[test]
fn an_element_that_is_never_found_is_told() {
    let start = "`find` finds nothing here: an element of the list is";
    tells(
        "find(tags, \"c\")",
        &[&format!("1:20 {start} \"a\" or \"b\"")],
    );
    tells(
        "find([len(x) for x in tags], x\"41\")",
        &[
            "1:14 `find` finds nothing here: one side is bytes, and an element of the list is an int",
        ],
    );
    quiet(&[
        "find(tags, \"b\")",
        "find(tags, cwd)",
        "find(cwd, \"c\")",
        // Its elements have their places whether they are met or not.
        "find([\"a\", \"b\"], kind(cwd))",
        "find([1, 2], \"a\")",
        "find([], x\"41\")",
        "find(unsaid, 3)",
        // No type says this of the elements, and `in` tells nothing of it either.
        "find(split(cwd, \"/\"), 3)",
        "3 in split(cwd, \"/\")",
    ]);
}

/// A `none` is told where the value is there for certain, and nowhere else.
#[test]
fn none_is_told_of_a_value_that_is_there_for_certain() {
    let there = "always has a value";
    for value in [
        "cwd == none",
        "shape == none",
        "file.stat(\"x\").size == none",
    ] {
        let all = of(value);
        assert!(
            all.len() == 1 && all[0].ends_with(there),
            "{value}: {all:?}"
        );
    }
    let named = told(
        "action a() {\n  let s = file.stat(\"x\")\n  let k = s.kind\n  if k != none { say \"x\" }\n}\n",
    );
    assert_eq!(
        named,
        ["4:11 `!=` always holds here: the other side always has a value"]
    );
    quiet(&[
        "mood == none",
        "mood != none",
        "maybe == none",
        "unsaid == none",
        "file.stat(\"x\").to == none",
        "kind(cwd) == none",
        "walk[0] == none",
        // One that is there passes something that may give `none`.
        "(first x in walk where x.kind == \"dir\") == none",
        "(first t in tags where t == \"a\") == none",
        "(if busy then cwd else none) == none",
        "(if busy then cwd else [cwd for x in [1]][0]) == none",
        "(if busy then [cwd for x in [1]][0] else cwd) == none",
        "(maybe ?? none) == none",
        "(maybe ?? cwd) == none",
        "(cwd or none) == none",
        "(busy and none) == none",
    ]);
    let steps = "action a() {\n  ask \"x\" as s else { say \"no\" }\n  if s == none { stop }\n  say s.how\n}\n";
    assert_eq!(told(steps), [""; 0]);
}

/// A type goes on with a name, a field, an element, and what keeps the elements of a list.
#[test]
fn a_type_goes_on_as_the_value_does() {
    let wrong = ["`==` never holds here"];
    for value in [
        "walk[0].kind == \"folder\"",
        "(first x in walk).kind == \"folder\"",
        "sort(walk, by=\"name\")[0].kind == \"folder\"",
        "reverse(tags)[0] == \"c\"",
        "any x in walk where x.kind == \"folder\"",
        "[x for x in walk where x.kind == \"folder\"]",
        "(let k = walk[0].kind; k == \"folder\")",
        "(let k = walk[0]; k).kind == \"folder\"",
        "(if busy then walk[0].kind else walk[1].kind) == \"folder\"",
        "[x.kind for x in walk][0] == \"folder\"",
    ] {
        let all = of(value);
        assert!(
            all.len() == 1 && all[0].contains(wrong[0]),
            "{value}: {all:?}"
        );
    }
    for source in [
        "let s = file.stat(\"x\")\nlet a = s.kind == \"folder\"\n",
        "fn of(p) = file.stat(p).kind\nlet a = of(\"x\") == \"folder\"\n",
        "fn f(p: \"in\" | \"out\") = p == \"over\"\n",
        "fn f(n: int) = n == \"1\"\n",
        "use \"lib.cotl\" as lib\nlet a = lib.here.kind == \"folder\"\n",
        "use \"lib.cotl\" as lib\nlet a = lib.kind_of(\"x\") == \"folder\"\n",
        "action a() {\n  ask \"x\" as s\n  if s.how == \"maybe\" { stop }\n}\n",
        "action a() {\n  ask \"x\" each t in tags as all\n  for s in all { if s.how == \"maybe\" { stop } }\n}\n",
        "action a() {\n  for line in lines { if line == \"left\" { stop } }\n}\n",
        "action a() {\n  for x in walk { if x.kind == \"folder\" { stop } }\n}\n",
        "on came when event.how == \"over\" { say \"x\" }\n",
        "on came { if event.how == \"over\" { say \"x\" } }\n",
        "on came, left when event.how == \"over\" { say \"x\" }\n",
        "on came when event.n == \"1\" { say \"x\" }\n",
    ] {
        assert_eq!(told(source).len(), 1, "{source}: {:?}", told(source));
    }
}

/// Where a value may be another one, nothing is told.
#[test]
fn what_may_be_another_value_is_not_told() {
    for source in [
        // A name that a `set` writes.
        "action a() {\n  let k = file.stat(\"x\").kind\n  set k = \"folder\"\n  if k == \"folder\" { stop }\n}\n",
        "action a() {\n  let s = file.stat(\"x\")\n  set s.kind = \"folder\"\n  if s.kind == \"folder\" { stop }\n}\n",
        // Also where the one that has the type is the later one.
        "action a() {\n  let k = \"folder\"\n  if busy { set k = file.stat(\"x\").kind }\n  if k == \"folder\" { stop }\n}\n",
        "keep last = \"\"\naction a() {\n  if last == 3 { stop }\n}\n",
        "fn f(p) = p == \"over\"\nlet a = f(file.stat(\"x\").kind)\n",
        "action a(p) {\n  if p == 3 { stop }\n}\n",
        // The events do not say the same of the field.
        "on came, left when event.n == \"1\" { say \"x\" }\n",
        "on came, left when event.how == none { say \"x\" }\n",
        "on came when event.n == none { say \"x\" }\n",
    ] {
        assert_eq!(told(source), [""; 0], "{source}");
    }
    quiet(&[
        "(maybe ?? \"folder\") == \"folder\"",
        "(file.stat(\"x\").kind or \"folder\") == \"folder\"",
        "(if busy then file.stat(\"x\").kind else \"folder\") == \"folder\"",
        "slice(file.stat(\"x\").kind, 0, 2) == \"fi\"",
        "cwd[0] == \"f\"",
        "either[0] == \"x\"",
    ]);
}

#[test]
fn each_element_that_is_written_after_in_is_told_by_itself() {
    let side = r#"this element is never met: the value before `in` is "file", "dir" or "link""#;
    tells(
        r#"file.stat("x").kind in ["dir", "folder", "file", 3]"#,
        &[&format!("1:40 {side}"), &format!("1:58 {side}")],
    );
    tells(
        r#"file.stat("x").kind not in ["folder"]"#,
        &[&format!("1:37 {side}")],
    );
    tells(
        "\"c\" in tags",
        &[r#"1:9 `in` never holds here: an element of the list is "a" or "b""#],
    );
    tells(
        "\"folder\" not in [x.kind for x in walk]",
        &[r#"1:9 `not in` always holds here: an element of the list is "file", "dir" or "link""#],
    );
    quiet(&[
        r#"file.stat("x").kind in ["dir", cwd]"#,
        // `in` looks for a part of a text, for a name of a record, and for an element.
        "\"c\" in cwd",
        "\"c\" in either",
        "\"c\" in file.stat(\"x\")",
        "\"c\" in unsaid",
        "\"a\" in tags",
        "cwd in tags",
        "\"c\" in [\"a\"]",
        "none in tags",
    ]);
}

#[test]
fn a_value_that_is_close_has_a_fix() {
    let one = |value: &str| {
        let mut all = findings(&format!("let a = {value}\n"));
        assert_eq!(all.len(), 1, "{all:?}");
        all.remove(0)
    };
    let close = one(r#"file.stat("x").kind == "fiel""#);
    assert_eq!(close.nearest, ["file"]);
    assert_eq!(close.fix.as_deref(), Some("\"file\""));
    assert_eq!(close.bytes, (31, 37));
    let far = one(r#"file.stat("x").kind == "folder""#);
    assert!(far.nearest.is_empty() && far.fix.is_none(), "{far:?}");
    // Of another kind, the hint says how one of the kind is written.
    for (value, hint) in [
        ("size == \"3\"", "without quotes"),
        ("busy == \"true\"", "`true` or `false`"),
        ("since == 3", ""),
    ] {
        let found = one(value);
        assert!(found.fix.is_none());
        assert!(
            found.hint.as_deref().unwrap_or_default().contains(hint),
            "{found:?}"
        );
    }
}

/// A condition that is computed in several places is told once, and a file is told of a
/// hundred at the most, in time that goes with its length.
#[test]
fn a_file_is_told_of_each_once() {
    let held = "on came held 5m when event.how == \"over\" { say \"x\" }\n";
    let all = findings(held);
    let of_it = all
        .iter()
        .filter(|finding| finding.code == Code::NeverEqual);
    assert_eq!(of_it.count(), 1, "{all:?}");
    let mut long = String::from("let k0 = file.stat(\"x\").kind\n");
    for at in 0..2000 {
        // Each stands on two of the one before: the way back is bounded.
        long.push_str(&format!(
            "let k{} = if busy then k{at} else k{at}\n",
            at + 1
        ));
        long.push_str(&format!("let c{at} = k{} == \"folder\"\n", at + 1));
    }
    let all = findings(&long);
    assert!(!all.is_empty() && all.len() <= 100, "{}", all.len());
    // A head that names many values, and as many comparisons with one that is not there.
    let names: Vec<String> = (0..20_000).map(|at| format!("\"value{at}\"")).collect();
    let mut many = format!("fn f(p: {}) = [", names.join("|"));
    many.push_str(&"p == \"valu\",\n".repeat(20_000));
    many.push_str("0]\n");
    let before = std::time::Instant::now();
    assert!(!findings(&many).is_empty());
    let took = before.elapsed();
    assert!(took.as_secs() < 20, "{took:?}");
}

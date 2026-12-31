//! `match` (RFC 0017, "The language: one of several records"): which part of it a value
//! takes, what that counts, and what is told before a run of a value that has no part, of a
//! part that is never taken, and of what a part knows of its value.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use cotl_core::tools::{load_of_any_kinds, same};
use cotl_core::{
    Ahead, Computed, Facts, Failure, FailureCode, Fallible, Files, Host, Pack, Place, UseError,
    Used, Value, check_file,
};

struct NoFacts;

impl Facts for NoFacts {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        let message = format!("no fact `{name}`");
        Err(Failure::new(FailureCode::NotThere, message))
    }
}

/// The files that others use, by their paths.
#[derive(Default)]
struct Disk(BTreeMap<&'static str, &'static str>);

impl Files for Disk {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        let text = self.0.get(path).ok_or("there is none")?;
        Ok(Used {
            name: format!("/lib/{path}"),
            text: (*text).to_owned(),
        })
    }
}

fn disk() -> Disk {
    let lib = "record moved { kind: \"moved\", by: int }\n\
               record still { kind: \"still\" }\n\
               record way = moved | still\n\
               fn read(t) = way(json.parse(t))\n";
    Disk([("lib.cotl", lib)].into_iter().collect())
}

fn host() -> Host {
    let place = r#"{"place": "run", "level": 3, "packs": ["io"], "calls": 100, "units": 100000}"#;
    let pack = r#"{"pack": "io", "version": 1, "cotl": 0, "actions": [{"name": "echo", "main": "value", "params": {"type": "object", "properties": {"value": {}}}}]}"#;
    let packs = vec![Pack::from_json(pack).expect("the pack")];
    Host::new(Place::from_json(place).expect("the place"), packs).expect("the host")
}

/// The records of every case, on lines of their own before it.
const HEAD: &str = r#"use "lib.cotl" as lib
record added { kind: "added", path: text, lines: int = 0 }
record removed { path: text, kind: "removed" | "gone" }
record renamed { kind: "renamed", from: text, to: text }
record other { kind: text, at: num = none }
record change = added | removed | renamed
record wide = added | removed | other
record holds { of: change, all: [change] = [], may: change = none, size: int = 1 }
record far = lib.moved | lib.still | added
record one { kind: "one", size: int }
record two { kind: "two", size: text }
record differ = one | two
fn same(x) = x
fn read(t) = change(json.parse(t))
"#;

fn each_of(source: &str) -> Vec<Computed> {
    let loaded = load_of_any_kinds("matches.cotl", source, &host(), &mut disk());
    let loaded = loaded.unwrap_or_else(|findings| panic!("{source}\n{findings:#?}"));
    let names: Vec<String> = loaded.lets().map(str::to_owned).collect();
    let compute = |name: &String| loaded.compute_checked(name, &mut NoFacts, &Ahead(0));
    let all = names.iter().map(compute);
    all.map(|computed| computed.expect("a `let` of the file"))
        .collect()
}

/// The findings of a file, each on a line: where, the code, the message, and what helps.
fn told(source: &str) -> Vec<String> {
    let found = check_file("matches.cotl", source, &host(), &mut disk());
    let shown = found.iter().map(|finding| {
        let mut shown = format!(
            "{}:{} {} {}",
            finding.start.line,
            finding.start.column,
            finding.code.as_str(),
            finding.message
        );
        for (name, text) in [("fix", &finding.fix), ("hint", &finding.hint)] {
            if let Some(text) = text {
                shown += &format!(" | {name}: {text}");
            }
        }
        for near in &finding.nearest {
            shown += &format!(" | nearest: {near}");
        }
        shown
    });
    shown.collect()
}

/// What a file computes for `f(ARGUMENTS)`, with the units that this takes.
fn computed(function: &str, arguments: &str) -> Computed {
    let mut all = each_of(&format!("{HEAD}{function}\nlet value0 = f({arguments})\n"));
    all.pop().expect("a `let`")
}

fn written(value: &str) -> Value {
    let mut all = each_of(&format!("let value0 = {value}\n"));
    all.remove(0).value.expect(value)
}

const ADDED: &str = r#"{kind: "added", path: "a", lines: 7}"#;
const REMOVED: &str = r#"{kind: "removed", path: "b"}"#;
const GONE: &str = r#"{kind: "gone", path: "c"}"#;
const RENAMED: &str = r#"{kind: "renamed", from: "d", to: "e"}"#;
const COPIED: &str = r#"{kind: "copied", at: 2}"#;

/// A function, and what it gives for each of these arguments.
type Row<'a> = (&'a str, &'a [(&'a str, &'a str)]);

#[test]
fn the_first_part_that_fits_is_taken() {
    let rows: &[Row<'_>] = &[
        (
            "fn f(c: change) = match c {\n  added => f\"+ {c.path} ({c.lines})\"\n  removed => f\"- {c.path}\"\n  renamed => f\"{c.from} -> {c.to}\"\n}",
            &[
                (ADDED, "\"+ a (7)\""),
                (REMOVED, "\"- b\""),
                (GONE, "\"- c\""),
                (RENAMED, "\"d -> e\""),
            ],
        ),
        // In any order, several in a part, and on one line.
        (
            "fn f(c: change) = match c { renamed => [c.to]; removed | added => [c.path, c.kind] }",
            &[
                (ADDED, "[\"a\", \"added\"]"),
                (GONE, "[\"c\", \"gone\"]"),
                (RENAMED, "[\"e\"]"),
            ],
        ),
        // The value of a part may be of any kind, and stand on lines of its own.
        (
            "fn f(c: change) = 1 + (match c {\n  added =>\n    c.lines\n  else => 0\n})",
            &[(ADDED, "8"), (RENAMED, "1")],
        ),
        // The record that takes every other text, wherever it stands.
        (
            "fn f(w: wide) = match w {\n  other => [\"other\", w.kind, w.at]\n  added => [\"added\", w.lines]\n  removed => [\"removed\", w.path]\n}",
            &[
                (COPIED, "[\"other\", \"copied\", 2]"),
                (ADDED, "[\"added\", 7]"),
                (GONE, "[\"removed\", \"c\"]"),
            ],
        ),
        (
            "fn f(w: wide) = match w { other | added => w.kind; removed => \"-\" }",
            &[
                (COPIED, "\"copied\""),
                (ADDED, "\"added\""),
                (GONE, "\"-\""),
            ],
        ),
        // `none` is none of the records, and no other text either.
        (
            "fn f(w: wide = none) = match w { other => 1; added | removed => 2; none => 3 }",
            &[("", "3"), (COPIED, "1"), (GONE, "2")],
        ),
        (
            "fn f(w: wide = none) = match w { added | none => 1; other => 2; removed => 3 }",
            &[("", "1"), (ADDED, "1"), (COPIED, "2"), (REMOVED, "3")],
        ),
        // A field, a field of a field, and an element that has a name.
        (
            "fn f(h: holds) = match h.of { added => h.of.lines; else => h.of.kind }",
            &[
                (&format!("{{of: {ADDED}}}"), "7"),
                (&format!("{{of: {GONE}}}"), "\"gone\""),
            ],
        ),
        (
            "fn f(h: holds) = [match c { added => c.lines; removed => c.path; renamed => c.to } for c in h.all]",
            &[(
                &format!("{{of: {GONE}, all: [{ADDED}, {RENAMED}, {GONE}]}}"),
                "[7, \"e\", \"c\"]",
            )],
        ),
        // A value that has no name is computed once.
        (
            "fn f(x) = match change(x) { added => \"a\"; removed => \"r\"; renamed => \"n\" }",
            &[(ADDED, "\"a\""), (GONE, "\"r\""), (RENAMED, "\"n\"")],
        ),
        // A `match` in a part of another knows what that part does.
        (
            "fn f(c: change) = match c {\n  added | removed => match c {\n    added => c.lines\n    removed => match c.kind { \"removed\" => 1; \"gone\" => 2 }\n  }\n  renamed => c.to\n}",
            &[
                (ADDED, "7"),
                (REMOVED, "1"),
                (GONE, "2"),
                (RENAMED, "\"e\""),
            ],
        ),
        // Written values are held against it as with `==`.
        (
            "fn f(x) = match x {\n  \"open\" | \"closed\" => 1\n  1 | 28 | -2.5 => 2\n  x\"01\" | x\"02\" => 3\n  1s | -1m => 4\n  true => 5\n  none => 6\n  else => 7\n}",
            &[
                ("\"open\"", "1"),
                ("\"closed\"", "1"),
                ("\"ope\"", "7"),
                ("1", "2"),
                ("1.0", "2"),
                ("28", "2"),
                ("-2.5", "2"),
                ("2.5", "7"),
                ("x\"02\"", "3"),
                ("x\"03\"", "7"),
                ("1s", "4"),
                ("1000ms", "4"),
                ("-60s", "4"),
                ("true", "5"),
                ("false", "7"),
                ("none", "6"),
                ("[1]", "7"),
                ("{kind: 1}", "7"),
            ],
        ),
        (
            "fn f(b: bool, o: \"open\" | \"closed\" = none) = match b {\n  true => match o { \"open\" => 1; \"closed\" => 2; none => 3 }\n  false => 4\n}",
            &[
                ("true, \"open\"", "1"),
                ("true, \"closed\"", "2"),
                ("true", "3"),
                ("false", "4"),
            ],
        ),
        // The first that fits, though another does too.
        (
            "fn f(x) = match x { 1 => \"a\"; 1.0 => \"b\"; else => \"c\" }",
            &[("1", "\"a\""), ("1.0", "\"a\"")],
        ),
        // An `else` alone computes the value all the same.
        ("fn f(x) = match x.y { else => 1 }", &[("{y: 2}", "1")]),
        (
            "fn f(x) {\n  match x.y { else { return 1 } }\n}",
            &[("{y: 2}", "1")],
        ),
        // Steps.
        (
            "fn f(c: change) {\n  let n = 1\n  match c {\n    added {\n      set n = c.lines\n      set n += 1\n    }\n    removed pass\n    else { return c.to }\n  }\n  return n\n}",
            &[(ADDED, "8"), (GONE, "1"), (RENAMED, "\"e\"")],
        ),
        // Without an `else`, where each part leaves the function, nothing comes after it.
        (
            "fn f(c: change) {\n  match c {\n    added { return c.lines }\n    removed | renamed { return 0 }\n  }\n}\nlet sum = f(change({kind: \"gone\", path: \"\"})) + 1",
            &[(ADDED, "7"), (GONE, "0")],
        ),
        // A part that gives the name another value reads that.
        (
            "fn f(x: change) {\n  let c = x\n  match c {\n    added {\n      set c = renamed({kind: \"renamed\", from: \"x\", to: \"y\"})\n      return c.kind\n    }\n    removed { return c.path }\n    renamed { return c.to }\n  }\n}",
            &[(ADDED, "\"renamed\""), (GONE, "\"c\""), (RENAMED, "\"e\"")],
        ),
        // A `for` that a part leaves and goes on.
        (
            "fn f(h: holds) {\n  let all = []\n  for c in h.all {\n    match c {\n      added { continue }\n      removed { set all += [c.path] }\n      renamed { break }\n    }\n  }\n  return all\n}",
            &[(
                &format!("{{of: {GONE}, all: [{ADDED}, {GONE}, {REMOVED}, {RENAMED}, {GONE}]}}"),
                "[\"c\", \"b\"]",
            )],
        ),
        // The value of a file's `let`, and of a file that is used.
        (
            "let c = change({kind: \"added\", path: \"a\", lines: 3})\nfn f(x) = match c { added => c.lines + x; removed | renamed => 0 }",
            &[("1", "4")],
        ),
        (
            "fn f(x) = match lib.read(x) { lib.moved => 1; lib.still => 2 }",
            &[
                ("'{\"kind\": \"still\"}'", "2"),
                ("'{\"kind\": \"moved\", \"by\": 1}'", "1"),
            ],
        ),
        (
            "fn f(x) {\n  let w = far(x)\n  return match w { lib.moved => w.by; added => w.lines; lib.still => none }\n}",
            &[
                ("{kind: \"still\"}", "none"),
                ("{kind: \"moved\", by: 5}", "5"),
                (ADDED, "7"),
            ],
        ),
        // One that was read as a record alone is one of those that a declaration names.
        (
            "fn f(x) {\n  let a = if x then added({kind: \"added\", path: \"a\"}) else renamed({kind: \"renamed\", from: \"\", to: \"b\"})\n  return match a { added => a.path; renamed => a.to }\n}",
            &[("1", "\"a\""), ("0", "\"b\"")],
        ),
    ];
    let mut wrong = Vec::new();
    for (function, all) in rows {
        let found = told(&format!("{HEAD}{function}\n"));
        let errors = found.iter().filter(|one| !one.contains(" never_equal "));
        for one in errors {
            wrong.push(format!("{function}\n{one}"));
        }
        for (arguments, wanted) in *all {
            let given = computed(function, arguments).value;
            let is_right = given
                .as_ref()
                .is_ok_and(|given| same(given, &written(wanted)));
            if !is_right {
                wrong.push(format!(
                    "{function}\nf({arguments}): {given:?}, and not {wanted}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}

/// The same choice with `if`, which reads the tag once: a `match` gives what it gives, and
/// takes as many units.
#[test]
fn a_match_counts_what_its_tests_do() {
    let by_match = "fn f(c: change) {\n  match c {\n    added { return c.lines }\n    removed { return c.path }\n    renamed { return c.to }\n  }\n}";
    let by_if = "fn f(c) {\n  let t = c.kind\n  if t == \"added\" { return c.lines }\n  else if t in [\"removed\", \"gone\"] { return c.path }\n  else if t == \"renamed\" { return c.to }\n  else { fail \"no\" }\n}";
    for given in [ADDED, REMOVED, GONE, RENAMED] {
        // The other one is read before it is given to a function that knows nothing of it.
        let read = format!("change({given})");
        let (one, other) = (computed(by_match, given), computed(by_if, &read));
        let values = (one.value.expect(given), other.value.expect(given));
        assert!(same(&values.0, &values.1), "{given}");
        // The reading counts one more there, and so does the list behind `in` with its two.
        let more = if given == ADDED { 1 } else { 4 };
        assert_eq!(one.units + more, other.units, "{given}");
    }
    let by_match = "fn f(x) = match x { \"a\" | \"b\" => 1; 3 => 2; else => 3 }";
    let by_if = "fn f(x) = if x in [\"a\", \"b\"] then 1 else if x == 3 then 2 else 3";
    for given in ["\"a\"", "\"b\"", "3", "none"] {
        let (one, other) = (computed(by_match, given), computed(by_if, given));
        // The texts of a part are there when it runs, and the list behind `in` is made.
        assert_eq!(one.units + 3, other.units, "{given}");
    }
    // What has no name is computed once, whichever part fits.
    let twice = "fn f(x) = match x + 1 { 1 => 1; 2 => 2; 3 => 3; else => 4 }";
    let once = "fn f(x) = x + 1";
    let added = |given: &str| computed(twice, given).units - computed(once, given).units;
    // Two tests more, each an `if` and a comparison.
    assert_eq!(added("2") - added("0"), 4);
    assert_eq!(added("2"), added("3"));
    let twice =
        "fn f(x) = match len([n for n in range(100)]) + x { 1 => 1; 2 => 2; 100 => 3; else => 4 }";
    let once = "fn f(x) = len([n for n in range(100)]) + x";
    let by_match = computed(twice, "1").units;
    assert!(by_match < computed(once, "1").units + 10, "{by_match}");
    // A text that a part makes longer has no second holder, so it is not copied for that.
    let grown = |body: &str| {
        let made = "let s = {t: join([\"0123456789abcdef\" for n in range(400)], \"\")}";
        let of = format!(
            "fn f(n) {{\n  {made}\n  for i in range(n) {{\n    {body}\n  }}\n  return len(s.t)\n}}"
        );
        computed(&of, "20").units
    };
    let by_match = grown("match s.t { \"\" pass; else { set s.t += \"x\" } }");
    let by_if =
        grown("let t = s.t\n    if t != \"\" {\n      set t = \"\"\n      set s.t += \"x\"\n    }");
    // The two parts of the `set` that lets the text go there.
    assert_eq!(by_match + 20, by_if);
}

/// A value that lies in a field is read once, whatever the parts are and however deep it lies.
/// So what a part that is not taken would do changes no count.
#[test]
fn a_field_is_read_once() {
    let first = |of: &str, set: &str| {
        let source = format!(
            "fn f(p) {{\n  let r = p\n  match {of} {{\n    1 {{ {set}return 10 }}\n    2 {{ return 20 }}\n    3 {{ return 30 }}\n    else {{ return 0 }}\n  }}\n}}"
        );
        move |given: &str| {
            let computed = computed(&source, given);
            (computed.value.expect("a number"), computed.units)
        }
    };
    let (sets, plain) = (first("r.a", "set r = {a: 0}; "), first("r.a", ""));
    for (given, value) in [("{a: 2}", "20"), ("{a: 3}", "30"), ("{a: 4}", "0")] {
        let ((one, units), (other, same_units)) = (sets(given), plain(given));
        assert!(same(&one, &written(value)) && same(&other, &one), "{given}");
        assert_eq!(units, same_units, "{given}");
    }
    // One field more is one unit more, and each part that does not fit counts its test.
    let of_depth = |depth: usize, last: &str| {
        let of = format!("r{}", ".a".repeat(depth));
        let given = format!("{}{last}{}", "{a: ".repeat(depth), "}".repeat(depth));
        // What is given counts as well, and is read here by another function.
        let read = computed("fn f(r) = 0", &given).units;
        first(&of, "set r = 0; ")(&given).1 - read
    };
    for depth in 1..12 {
        assert_eq!(
            of_depth(depth + 1, "2") - of_depth(depth, "2"),
            1,
            "{depth}"
        );
        assert_eq!(of_depth(depth, "3") - of_depth(depth, "2"), 1, "{depth}");
    }
    // The tag and the part for `none` read the value that was computed.
    let named = |of: &str, before: &str| {
        let source = format!(
            "fn f(h: holds) {{\n  {before}\n  return match {of} {{ added => 1; removed | renamed => 2; none => 3 }}\n}}"
        );
        move |given: &str| computed(&source, given)
    };
    let (there, let_first) = (named("h.may", "let x = 0"), named("x", "let x = h.may"));
    for (may, value) in [(", may: none", "3"), ("", "3")]
        .into_iter()
        .chain([(", may: {kind: \"added\", path: \"a\", lines: 3}", "1")])
    {
        let given = format!("{{of: {ADDED}{may}}}");
        let (one, other) = (there(&given), let_first(&given));
        let held = one
            .value
            .unwrap_or_else(|failure| panic!("{given}: {failure:?}"));
        assert!(same(&held, &written(value)), "{given}: {held:?}");
        // The `match` gives the value a place of its own.
        assert_eq!(one.units, other.units, "{given}");
    }
}

/// What a value fails with goes on, and no part has it.
#[test]
fn a_value_that_fails_is_the_failure_of_the_match() {
    let rows = [
        (
            "fn f(x) = match change(x) { added => 1; else => 2 }",
            "{kind: \"copied\"}",
            "bad_input",
        ),
        ("fn f(x) = match x.y { else => 2 }", "{}", "not_there"),
        (
            "fn f(x) = match x.y { none => 1; else => 2 }",
            "{}",
            "not_there",
        ),
    ];
    for (function, arguments, code) in rows {
        let failure = computed(function, arguments).value.expect_err(function);
        assert_eq!(failure.code.as_str(), code, "{function}");
    }
}

/// The checker asks for a part for every value. A run that comes upon one without a part
/// all the same fails, and does not go on as if there were nothing to do.
#[test]
fn a_value_that_no_part_has_is_a_failure() {
    for function in [
        "fn f(x) = match x { 1 => 1 }",
        "fn f(x) {\n  match x { 1 { return 1 } }\n  return 0\n}",
    ] {
        assert!(computed(function, "1").value.is_ok(), "{function}");
        let failure = computed(function, "2").value.expect_err(function);
        let message = "a value that no part of a `match` fits";
        assert_eq!(failure.message, message, "{function}");
    }
}

/// The findings of a value of a function whose parameters are of such types.
fn told_of(value: &str) -> Vec<String> {
    let line = HEAD.lines().count() + 1;
    let source = format!(
        "{HEAD}fn case(c: change, d: differ, f: far, h: holds, w: wide, m: change = none, k: int = none, p: \"open\" | \"closed\" = none, q: bool = none, t: text, b: bool, o: \"open\" | \"closed\", n: int, x) = {value}\n"
    );
    let told = told(&source);
    let of_line = format!("{line}:");
    let at = told.iter().map(|one| match one.split_once(' ') {
        Some((at, rest)) if at.starts_with(&of_line) => rest.to_owned(),
        _ => one.clone(),
    });
    at.collect()
}

fn hold(cases: &[(&str, &[&str])], told: impl Fn(&str) -> Vec<String>) {
    let mut wrong = Vec::new();
    for (value, wanted) in cases {
        let told = told(value);
        if told != *wanted {
            wrong.push(format!("{value}\n{told:#?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}

#[test]
fn every_value_has_its_part() {
    let others = "`else => VALUE` is the last part, and takes every other value";
    let needs = format!(
        "missing_case this `match` needs an `else`: its value may be one that no part has | hint: {others}"
    );
    let needs = needs.as_str();
    hold(
        &[
            (
                "match c { added => 1; removed => 2 }",
                &[
                    "missing_case no part of this `match` has `renamed` | hint: its part is written `renamed => VALUE`",
                ],
            ),
            (
                "match c { renamed => 2 }",
                &[
                    "missing_case no part of this `match` has `added` and `removed` | hint: their parts are written `added => VALUE` and `removed => VALUE`",
                ],
            ),
            (
                "match c { }",
                &[
                    "missing_case no part of this `match` has `added`, `removed` and `renamed` | hint: their parts are written `added => VALUE`, `removed => VALUE` and `renamed => VALUE`",
                ],
            ),
            ("match c { added => 1; else => 2 }", &[]),
            (
                "match f { lib.moved => 1; added => 2 }",
                &[
                    "missing_case no part of this `match` has `lib.still` | hint: its part is written `lib.still => VALUE`",
                ],
            ),
            // One that may be `none` has a part for that.
            (
                "match m { added => 1; removed => 2; renamed => 3 }",
                &[
                    "missing_case no part of this `match` has `none` | hint: its part is written `none => VALUE`",
                ],
            ),
            (
                "match h.may { added | removed => 1 }",
                &[
                    "missing_case no part of this `match` has `renamed` and `none` | hint: their parts are written `renamed => VALUE` and `none => VALUE`",
                ],
            ),
            (
                "match h.may { added | removed | renamed => 1; none => 2 }",
                &[],
            ),
            // The value is one of those that are left of it.
            (
                "match c { added => 1; else => match c { removed => 2; renamed => 3 } }",
                &[],
            ),
            (
                "match c { added => 1; else => match c { removed => 2 } }",
                &[
                    "missing_case no part of this `match` has `renamed` | hint: its part is written `renamed => VALUE`",
                ],
            ),
            // A bool, and the texts of a type.
            ("match b { true => 1; false => 2 }", &[]),
            ("match n > 1 { true => 1; false => 2 }", &[]),
            (
                "match b { true => 1 }",
                &[
                    "missing_case no part of this `match` has `false` | hint: its part is written `false => VALUE`",
                ],
            ),
            ("match o { \"open\" => 1; \"closed\" => 2 }", &[]),
            (
                "match o { \"open\" => 1 }",
                &[
                    "missing_case no part of this `match` has `\"closed\"` | hint: its part is written `\"closed\" => VALUE`",
                ],
            ),
            (
                "match c.kind { \"added\" => 1; \"removed\" | \"gone\" => 2; \"renamed\" => 3 }",
                &[],
            ),
            (
                "match c.kind { \"added\" => 1; \"removed\" => 2; \"renamed\" => 3 }",
                &[
                    "missing_case no part of this `match` has `\"gone\"` | hint: its part is written `\"gone\" => VALUE`",
                ],
            ),
            // Anything else may be more than is named.
            ("match t { \"a\" => 1 }", &[needs]),
            ("match n { 1 => 1 }", &[needs]),
            ("match x { true => 1; false => 2 }", &[needs]),
            ("match x { }", &[needs]),
            // The tag of the record that takes every other text is any.
            (
                "match w.kind { \"added\" => 1; \"removed\" => 2; \"gone\" => 3 }",
                &[needs],
            ),
            ("match w { added => 1; removed => 2; other => 3 }", &[]),
            (
                "match w { added => 1; removed => 2 }",
                &[
                    "missing_case no part of this `match` has `other` | hint: its part is written `other => VALUE`",
                ],
            ),
        ],
        told_of,
    );
    // Among steps a part has a block, and so has the hint.
    let steps = |body: &str| told(&format!("{HEAD}fn case(c: change, x) {{\n{body}\n}}\n"));
    let line = HEAD.lines().count() + 2;
    assert_eq!(
        steps("  match c {\n    added { return 1 }\n    removed pass\n  }"),
        [format!(
            "{line}:3 missing_case no part of this `match` has `renamed` | hint: its part is written `renamed {{ STEPS }}`"
        )]
    );
    assert_eq!(
        steps("  match x { 1 { return 1 } }"),
        [format!(
            "{line}:3 missing_case this `match` needs an `else`: its value may be one that no part has | hint: `else {{ STEPS }}` is the last part, and takes every other value"
        )]
    );
}

#[test]
fn a_part_that_is_never_taken_is_told() {
    hold(
        &[
            // What a part before it has.
            (
                "match c { added => 1; added | removed => 2; renamed => 3 }",
                &["never_equal `added` is never met here: a part before this one has it"],
            ),
            (
                "match c { added | added => 1; else => 2 }",
                &["never_equal `added` is never met here: this part names it already"],
            ),
            (
                "match n { 1 => 1; 1.0 => 2; else => 2 }",
                &["never_equal `1.0` is never met here: it stands before this"],
            ),
            (
                "match t { \"a\" | \"a\" => 1; else => 2 }",
                &["never_equal `\"a\"` is never met here: it stands before this"],
            ),
            // What the value is not.
            (
                "match added(x) { added => 1; removed => 2 }",
                &["never_equal `removed` is never met here: this value is `added`"],
            ),
            (
                "match c { added => 1; else => match c { added => 2; else => 3 } }",
                &[
                    "never_equal `added` is never met here: this value is one of `removed` and `renamed`",
                ],
            ),
            (
                "match o { \"open\" => 1; \"close\" => 2; \"closed\" => 3 }",
                &[
                    "never_equal this is never met here: the value of the `match` is \"open\" or \"closed\" | fix: \"closed\" | nearest: closed",
                ],
            ),
            (
                "match t { 1 => 1; else => 2 }",
                &[
                    "never_equal this is never met here: the value of the `match` is a text, and this is an int | hint: a text is written in quotes, and `int(t)` reads a number from one",
                ],
            ),
            (
                "match n { 1.5 => 1; else => 2 }",
                &[
                    "never_equal this is never met here: the value of the `match` is an int, and this is a num",
                ],
            ),
            ("match n { 1.0 => 1; else => 2 }", &[]),
            (
                "match c { \"added\" => 1; else => 2 }",
                &[
                    "never_equal this is never met here: the value of the `match` is a record, and this is a text",
                ],
            ),
            (
                "match c { none => 1; else => 2 }",
                &[
                    "never_equal this is never met here: the value of the `match` always has a value",
                ],
            ),
            ("match m { none => 1; else => 2 }", &[]),
            ("match x { none => 1; else => 2 }", &[]),
            // An `else` where every value has a part.
            (
                "match b { true => 1; false => 2; else => 3 }",
                &["never_equal this `else` is never taken: every value has a part before it"],
            ),
            (
                "match c { added | removed => 1; renamed => 2; else => 3 }",
                &["never_equal this `else` is never taken: every value has a part before it"],
            ),
            (
                "match m { added | removed => 1; renamed => 2; else => 3 }",
                &[],
            ),
            (
                "match o { \"open\" => 1; \"closed\" => 2; else => 3 }",
                &["never_equal this `else` is never taken: every value has a part before it"],
            ),
        ],
        told_of,
    );
}

/// No record behind the one that takes every other text is ever read, and a value that was
/// read as that one alone may have the text of any other.
#[test]
fn the_record_that_takes_every_text_is_the_last_that_is_met() {
    let of = |source: &str| {
        let told = told(&format!("{HEAD}record late {{ kind: \"late\" }}\n{source}"));
        let bare = told.iter().filter(|one| !one.contains(" is never read: "));
        let bare = bare.map(|one| one.split(" | ").next().unwrap_or(one));
        bare.map(|one| one.split_once(' ').expect("a place").1.to_owned())
            .collect::<Vec<_>>()
    };
    let all = "record all = added | other | late\n";
    assert_eq!(
        of(&format!(
            "{all}fn f(v: all) = match v {{ added => 1; other => 2 }}\n"
        )),
        [""; 0]
    );
    assert_eq!(
        of(&format!(
            "{all}fn f(v: all) = match v {{ late => 0; added => 1; other => 2 }}\n"
        )),
        ["never_equal `late` is never met here: this value is one of `added` and `other`"]
    );
    assert_eq!(
        of("fn f(v: other) = match v { added => 1; other => 2 }\n"),
        [
            "bad_kind `added` is a record, and nothing says that this value was read as one of several records"
        ]
    );
}

/// One part has the value `none`: in each of the others the value is known not to be that.
#[test]
fn a_part_knows_whether_its_value_may_be_none() {
    let lacks = "missing_case no part of this `match` has `none` | hint: its part is written `none => VALUE`";
    let rows = [
        (
            "match m { none => 0; else => match m { added => 1; removed => 2; renamed => 3 } }",
            &[][..],
        ),
        (
            "match m { else => match m { added => 1; removed => 2; renamed => 3 } }",
            &[lacks],
        ),
        (
            "match m { added => 1; else => match m { removed => 2; renamed => 3 } }",
            &[lacks],
        ),
        (
            "match m { added | none => match m { added => 1 }; else => 2 }",
            &[lacks],
        ),
        (
            "match m { added => match m { added => 1 }; else => 2 }",
            &[],
        ),
        (
            "match m { none => 0; none | added => match m { added => 1 }; else => 2 }",
            &["never_equal `none` is never met here: it stands before this"],
        ),
        // And of a value that is no record.
        ("match k { none => 0; else => k + 1 }", &[]),
        (
            "match p { none => 0; else => match p { \"open\" => 1; \"closed\" => 2 } }",
            &[],
        ),
        (
            "match p { else => match p { \"open\" => 1; \"closed\" => 2 } }",
            &[lacks],
        ),
        (
            "match q { true => 1; none => 2; false => match q { true => 1; false => 2 } }",
            &[],
        ),
    ];
    hold(&rows, told_of);
}

#[test]
fn a_part_with_a_record_needs_a_value_that_was_read_as_one() {
    let not_read = "bad_kind `added` is a record, and nothing says that this value was read as one of several records";
    let named = format!("{not_read} | hint: read it first: `let x = change(x)`");
    let other = format!("{not_read} | hint: read it first: `let x = change(x.y)`, and `match x`");
    let text = format!("{not_read} | hint: read it first: `let t = change(t)`");
    hold(
        &[
            ("match x { added => 1; else => 2 }", &[&named]),
            ("match x.y { added => 1; else => 2 }", &[&other]),
            ("match t { added => 1; else => 2 }", &[&text]),
            // One that no declaration names with another.
            (
                "match x { holds => 1; else => 2 }",
                &[
                    "bad_kind `holds` is a record, and nothing says that this value was read as one of several records | hint: `record NAME = holds | OTHER` declares that a value is one of these records, and `NAME(x)` reads it as one",
                ],
            ),
            // One of another declaration.
            (
                "match c { added => 1; other => 2; else => 3 }",
                &[
                    "bad_kind `other` is no record of `change`, by which this value was read | hint: the records of `change` are `added`, `removed` and `renamed`",
                ],
            ),
            // The record that takes every other text, where the value was read by it alone: it
            // may have the text of another.
            (
                "match same(x) { other => 1; else => 2 }",
                &[
                    "bad_kind `other` is a record, and nothing says that this value was read as one of several records | hint: read it first: `let x = wide(same(x))`, and `match x`",
                ],
            ),
            // No record, and one that stands for several.
            (
                "match c { addd => 1; else => 2 }",
                &["syntax `addd` is no record that the file declares | nearest: added"],
            ),
            (
                "match t { n => 1; else => 2 }",
                &[
                    "syntax `n` is no record that the file declares | hint: a part names a record, or has a value as it is written: `if VALUE == n` holds a value against one that has a name",
                ],
            ),
            (
                "match c { change => 1; else => 2 }",
                &[
                    "syntax `change` is itself one of several records, and a part names those that are declared with fields | hint: the records of `change`, in its place",
                ],
            ),
            (
                "match f { lib.move => 1; else => 2 }",
                &[
                    "syntax the file that `lib` names declares no record `move` | nearest: lib.moved",
                ],
            ),
        ],
        told_of,
    );
    // A `set` of a place in the name may have changed the tag.
    let steps = |body: &str| {
        told(&format!(
            "{HEAD}fn case(x: change) {{\n  let c = x\n{body}\n}}\n"
        ))
    };
    let line = HEAD.lines().count() + 4;
    assert_eq!(
        steps("  set c.kind = \"removed\"\n  match c { added { return 1 }; else pass }"),
        [format!(
            "{line}:13 bad_kind `added` is a record, and nothing says that this value was read as one of several records | hint: read it first: `let c = change(c)`"
        )]
    );
    assert_eq!(
        steps(
            "  set c.kind = \"removed\"\n  let n = change(c)\n  match n { added { return 1 }; else pass }"
        ),
        [""; 0]
    );
}

#[test]
fn a_part_knows_which_records_its_value_may_be() {
    let without = |field: &str, records: &str, one: &str, of: &str| {
        format!(
            "no_field `change` may be a record without a field `{field}`: {records} | hint: a part `{one}` of `match {of}` can read it"
        )
    };
    hold(
        &[
            (
                "match c { added => c.lines; removed | renamed => c.kind }",
                &[],
            ),
            (
                "match c { added | renamed => c.to; removed => c.path }",
                &[&without("to", "`added`", "renamed", "c")],
            ),
            (
                "match c { added => c.from; else => 1 }",
                &[
                    "no_field `added` declares no field `from` | hint: its fields are `kind`, `path`, `lines`",
                ],
            ),
            (
                "match c { added => 1; else => c.path }",
                &[&without("path", "`renamed`", "removed", "c")],
            ),
            // What the parts before an `else` have is not in it.
            ("match c { renamed => 1; else => c.path }", &[]),
            ("match m { none => 1; renamed => 2; else => m.path }", &[]),
            // Neither is what the parts before it say of `none`.
            ("match k { none => 0; else => k + 1 }", &[]),
            ("match k { 1 | none => 0; else => k + 1 }", &[]),
            (
                "match m { added | none => 0; removed | renamed => len(m.kind) }",
                &[],
            ),
            // The kinds of a field are those of the records that are left.
            ("match d { one => d.size + 1; two => d.size + \"a\" }", &[]),
            (
                "match d { one => d.size + \"a\"; two => 1 }",
                &[
                    "bad_kind `+` takes two numbers, two texts, two lists or bytes on both sides, or a time or a duration and a duration: these are an int and a text | hint: `f\"…{VALUE}…\"` writes a value into a text, and `int(t)` reads a number from one",
                ],
            ),
            // A field of a record, wherever it is read.
            (
                "match h.of { added => h.of.path + h.of.path; else => \"\" }",
                &[],
            ),
            (
                "match h.of { added => [h.of.lines for y in h.all]; else => [] }",
                &[],
            ),
            // Another name that has the same word is another value.
            (
                "match c { added => [c.lines for c in h.all]; else => [] }",
                &[&without("lines", "`removed` and `renamed`", "added", "c")],
            ),
            // Outside of the part it is what it was.
            (
                "[match c { added => 1; else => 2 }, c.lines]",
                &[&without("lines", "`removed` and `renamed`", "added", "c")],
            ),
        ],
        told_of,
    );
    // Where a part gives the name another value, it is what that is.
    let steps = |body: &str| {
        told(&format!(
            "{HEAD}fn case(x: change, y: change) {{\n  let c = x\n  let n = y\n{body}\n}}\n"
        ))
    };
    let line = HEAD.lines().count() + 6;
    assert_eq!(
        steps("  match c {\n    added { set c = n\n    return c.path }\n    else pass\n  }"),
        [format!(
            "{line}:14 {}",
            without("path", "`renamed`", "added", "c")
        )]
    );
    // Up to there it is what the part fits, also in the value that is given to it, and where the
    // block that gives it is left.
    let known = [
        "added { let p = c.path + f\"{c.lines}\"\n    set c = n\n    return p }",
        "added { set c = renamed({kind: \"renamed\", from: c.path, to: \"\"}) }",
        "added { if n.kind == \"added\" { set c = n } else { return c.path }\n    return 1 }",
        "added { if n.kind == \"added\" { set c = n\n    return 2 }\n    return c.path }",
        "added { for x in [c.path, c.path] { set c = n }\n    return 1 }",
        "added { while n.kind == \"added\" { set n = c }\n    return c.path }",
        "added { match n { added { set c = n\n    return 1 }; else pass }\n    return c.path }",
        "added { match n { added { set n = c }; else { return c.path } }\n    return c.lines }",
    ];
    for part in known {
        let body = format!("  match c {{\n    {part}\n    else pass\n  }}");
        assert_eq!(steps(&body), [""; 0], "{part}");
    }
    let lost = [
        "added { if n.kind == \"added\" { set c = n }\n    return c.path }",
        "added { if n.kind == \"added\" { set c = n } else if c.lines == 1 { return 1 } else { set c = n }\n    return c.path }",
        "added { for x in [1, 2] { let p = c.path\n    set c = n } }",
        "added { while c.path != \"\" { set c = n } }",
        "added { while true { if c.path == \"\" { break }\n    match n { added { set c = n }; else pass } } }",
        "added { match n { added { set c = n }; else pass }\n    return c.path }",
    ];
    for part in lost {
        let body = format!("  match c {{\n    {part}\n    else pass\n  }}");
        let told = steps(&body);
        assert_eq!(told.len(), 1, "{part}\n{told:#?}");
        assert!(told[0].contains(" no_field "), "{part}\n{told:#?}");
    }
    // The value of a `match` without an `else` is what its parts give, and nothing more.
    assert_eq!(
        told(&format!(
            "{HEAD}fn a(c: change) = match c {{ added => 1; removed | renamed => 2 }}\nfn b(c: change) {{\n  match c {{ added {{ return 1 }}; removed | renamed {{ return 2 }} }}\n}}\nlet v = [upper(a(change({ADDED}))), upper(b(change({ADDED})))]\n"
        ))
        .len(),
        2
    );
}

/// A `defer` of a part is done when the part is left, behind each `set` in it.
#[test]
fn a_deferred_step_of_a_part_knows_what_stays() {
    let steps = |part: &str| {
        told(&format!(
            "{HEAD}action case(x: change, y: change) {{\n  let c = x\n  let n = y\n  match c {{\n    added {{\n{part}\n    }}\n    else pass\n  }}\n}}\n"
        ))
    };
    assert_eq!(steps("defer { echo c.path }\necho c.lines"), [""; 0]);
    assert_eq!(steps("defer { set c = n }\necho c.path"), [""; 0]);
    for part in [
        "defer { echo c.path }\nset c = n",
        "defer { echo c.path }\ndefer { set c = n }\necho 1",
        "defer { set c = n\necho c.path }\necho 1",
        "echo c.lines else { set c = n }\necho c.path",
    ] {
        let told = steps(part);
        assert_eq!(told.len(), 1, "{part}\n{told:#?}");
        assert!(told[0].contains(" no_field "), "{part}\n{told:#?}");
    }
}

/// Many records: a name that may be more than three of them, one that is given ten in turn,
/// and a part with four.
#[test]
fn of_many_records_it_is_known_which() {
    let mut head = String::new();
    let mut names = Vec::new();
    for at in 0..10 {
        head += &format!("record r{at} {{ kind: \"{at}\", f{at}: int, all: int }}\n");
        names.push(format!("r{at}"));
    }
    head += &format!("record every = {}\n", names.join(" | "));
    let parts = names.iter().enumerate();
    let parts: Vec<String> = parts
        .map(|(at, name)| format!("{name} => v.f{at}"))
        .collect();
    let every = parts.join("; ");
    let texts: &[(String, usize)] = &[
        // Ten in turn, each by its own record.
        (
            format!(
                "fn f(x) {{\n  let v = r0(x)\n{}  return match v {{ {every} }}\n}}\n",
                (1..10).map(|at| format!("  if x == {at} {{ set v = r{at}(x) }}\n")).collect::<String>()
            ),
            0,
        ),
        // Four of one `if`.
        (
            "fn f(x) {\n  let v = if x == 1 then r0(x) else if x == 2 then r1(x) else if x == 3 then r2(x) else r3(x)\n  return match v { r0 | r1 | r2 | r3 => v.all; else => 0 }\n}\n".into(),
            // The names of the records are not known one by one then.
            0,
        ),
        (
            "fn f(v: every) = match v { r0 | r1 | r2 | r3 => v.all; else => v.all }\n".into(),
            0,
        ),
        (
            "fn f(v: every) = match v { r0 | r1 | r2 | r3 => v.f1; else => v.all }\n".into(),
            1,
        ),
        // In a loop that gives the name one after the other.
        (
            format!(
                "fn f(x) {{\n  let v = r0(x)\n  while x {{\n{}  }}\n  return match v {{ {every} }}\n}}\n",
                (1..5).map(|at| format!("    if v.all == {at} {{ set v = r{at}(v) }}\n")).collect::<String>()
            ),
            0,
        ),
    ];
    for (text, count) in texts {
        let told = told(&format!("{head}{text}"));
        assert_eq!(told.len(), *count, "{text}\n{told:#?}");
    }
    let all = each_of(&format!(
        "{head}{}let value0 = [f(x) for x in [{}]]\n",
        texts[2].0,
        (0..10)
            .map(|at| format!("every({{kind: \"{at}\", f{at}: 1, all: {at}}})"))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    let wanted = written("[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]");
    assert!(same(all[0].value.as_ref().expect("a list"), &wanted));
}

/// A function, a name and a field that are called `match` stay what they are.
#[test]
fn the_word_is_a_name_wherever_no_value_stands_behind_it() {
    let rows = [
        ("fn match(x) = x + 1\nlet value0 = match(1)\n", "2"),
        (
            "fn match(x) = x\nlet value0 = [match(x) for x in [1]]\n",
            "[1]",
        ),
        ("let match = [1, 2]\nlet value0 = match[1]\n", "2"),
        ("let match = {a: 3}\nlet value0 = match.a\n", "3"),
        ("let match = 4\nlet value0 = match\n", "4"),
        ("let match = 4\nlet value0 = match - 1\n", "3"),
        ("let match = 4\nlet value0 = {match: match}.match\n", "4"),
        (
            "let match = 4\nlet value0 = if match in [4] then 1 else 2\n",
            "1",
        ),
        (
            "fn f(match) {\n  if match not in [1] {\n    return 1\n  }\n  return 2\n}\nlet value0 = f(2)\n",
            "1",
        ),
        (
            "fn f(match) {\n  if match starts \"a\" { return 1 }\n  if match ends \"b\" { return 2 }\n  if match matches \"*c*\" { return 3 }\n  return 4\n}\nlet value0 = [f(\"a\"), f(\"b\"), f(\"xcx\"), f(\"d\")]\n",
            "[1, 2, 3, 4]",
        ),
        (
            "fn f(match) {\n  if match and match != 1 { return 1 }\n  if match or false { return 2 }\n  return 3\n}\nlet value0 = [f(2), f(1), f(0)]\n",
            "[1, 2, 3]",
        ),
        (
            "fn f(match) {\n  for x in match { return x }\n  return 0\n}\nlet value0 = f([5])\n",
            "5",
        ),
        (
            "fn f(xs, match) {\n  let all = []\n  for x in xs take match { set all += [x] }\n  return all\n}\nlet value0 = f([5, 6], 1)\n",
            "[5]",
        ),
        // In an `example` a record stands behind a few words, and no part.
        (
            "let match = 4\nexample match gives 4\nlet value0 = match\n",
            "4",
        ),
        (
            "let match = 4\nexample match given {} gives 4\nexample match given { event_name: \"a\" } gives 4\nexample match given {\"event_name\": \"a\"} gives match\nexample match given {(\"a\" + \"b\"): 1} gives 4\nexample match given {'event_name': 'a'} gives 4\nexample match given {_n: 1} gives 4\nlet value0 = match\n",
            "4",
        ),
        (
            "let match = json.parse(\"{\")\nexample match fails {code: \"bad_input\"}\nlet value0 = 5\n",
            "5",
        ),
        (
            "let given = \"a\"\nexample match given { \"a\" => 1; else => 2 } gives 1\nlet value0 = match given { \"a\" => 1; else => 2 }\n",
            "1",
        ),
        (
            "fn f(keeps) {\n  match keeps { \"a\" { return 1 }; else { return 2 } }\n}\nfn g(fails) = match fails {\n  1 | 2 => 1\n  else => 2\n}\nlet value0 = [f(\"a\"), g(3)]\n",
            "[1, 2]",
        ),
        // And the word is the language's in the value of one that has the name.
        // A record may be called as other languages begin a part.
        (
            "record case { k: \"a\", n: int }\nrecord default { k: \"b\" }\nrecord both = case | default\nfn f(v: both) = match v { case => v.n; default => 2 }\nfn g(v: both) = match v {\n  default => 3\n  case => v.n\n}\nlet value0 = [f({k: \"a\", n: 1}), f({k: \"b\"}), g({k: \"b\"})]\n",
            "[1, 2, 3]",
        ),
        // A word between two values goes on with the value.
        (
            "fn f(x, y) = match x and y { true => 1; false => 2; else => 3 }\nlet value0 = [f(1 == 1, 1 == 1), f(1 == 1, 1 == 2)]\n",
            "[1, 2]",
        ),
        (
            "fn f(x) = match x in [1] { true => 1; false => 2 }\nfn g(x) = match x starts \"a\" { true => 1; false => 2 }\nlet value0 = [f(1), f(2), g(\"ab\"), g(\"b\")]\n",
            "[1, 2, 1, 2]",
        ),
        (
            "let match = 4\nlet value0 = [match true { true => 1; false => 2 }, match none { 1 => 1; else => 3 }]\n",
            "[1, 3]",
        ),
        (
            "fn match(x) = match x { 1 => 2; else => match(1) }\nlet value0 = [match(1), match(7)]\n",
            "[2, 2]",
        ),
        (
            "fn f(match) = match match { 1 => 2; else => match }\nlet value0 = [f(1), f(7)]\n",
            "[2, 7]",
        ),
        (
            "fn f(c) = [match c\n  .kind { \"a\" => 1; else => 2 }]\nlet value0 = f({kind: \"a\"})\n",
            "[1]",
        ),
    ];
    for (source, wanted) in rows {
        let all = each_of(source);
        let given = all.last().expect("a `let`").value.as_ref();
        let given = given.unwrap_or_else(|failure| panic!("{source}\n{failure:?}"));
        assert!(same(given, &written(wanted)), "{source}\n{given:?}");
    }
    // It is read as one before `keeps` too, which stands behind an action or a rule alone.
    assert_eq!(
        told("let match = 4\nexample match keeps {n: 1}\n"),
        [
            "2:21 bad_example an example of a value sets no kept value | hint: `keeps` stands in an example of a rule or of an action, directly after it: `example {NAME: VALUE} keeps {NAME: VALUE}`"
        ]
    );
    // An action of that name, with what may stand behind the value of a step.
    let uses = [
        "match \"a\"",
        "match \"a\" to=\"b\"",
        "match \"a\" else { echo 1 }",
        "match \"a\" else pass",
        "match \"a\" each x in [1, 2] else { echo 1 }",
        "match value=\"a\"",
    ];
    for step in uses {
        let file = format!(
            "action match(value: text, to = \"\") {{\n  echo f\"{{value}}{{to}}\"\n}}\naction use() {{\n  {step}\n}}\n"
        );
        assert_eq!(told(&file), [""; 0], "{step}");
    }
}

/// What is written in another way than a `match` is.
#[test]
fn a_match_that_is_written_wrongly_is_told() {
    let ends = "a part ends with its line, or at `;`";
    let value = "a part of a `match` that is a value has `=> VALUE`, and no block";
    let fits = "it has the name of a record, or a text, a number, a duration, bytes, `true`, `false` or `none`, as it is written";
    let rows: &[(&str, String)] = &[
        ("match c { added { c.path }; else => 1 }", format!("{value} | fix: => c.path")),
        (
            "match c { added { let a = 1 }; else => 1 }",
            format!("{value} | hint: steps stand in the parts of a `match` that is itself a step"),
        ),
        ("match c { added: 1; else => 1 }", "`:` where `=>` was expected | fix:  =>".into()),
        ("match c { added => 1, else => 1 }", "a part of a `match` ends with its line, or at `;` | fix: ;".into()),
        ("match c { added => 1 else => 1 }", format!("`else` after the end of a part | hint: {ends}")),
        ("match c { else => 1; added => 1 }", "`else` is the last part: it fits whatever no part before it does".into()),
        ("match c { _ => 1 }", "`_` is `else` here | fix: else".into()),
        ("match c { default => 1 }", "`default` is `else` here | fix: else".into()),
        ("match c { case added => 1; else => 1 }", "a part begins with what it fits, and has no `case` before it | fix: ".into()),
        ("match c { added or removed => 1; else => 1 }", "`or` between what a part fits is `|` | fix: |".into()),
        ("match c { added || removed => 1; else => 1 }", "`||` between what a part fits is `|` | fix: |".into()),
        ("match c { added, removed => 1; else => 1 }", "`,` between what a part fits is `|` | fix:  |".into()),
        (
            "match c { added if n > 1 => 1; else => 1 }",
            "`if` after what a part fits: a part has no condition | hint: an `if` stands inside the part, or in the place of the `match`".into(),
        ),
        (
            "match c { added(p) => 1; else => 1 }",
            "`added(` where a part names a record alone | hint: in the part of `added` the value has the fields of that record, and they are read from the value".into(),
        ),
        (
            "match x { [1] => 1; else => 1 }",
            format!("a list is nothing that a part fits: {fits} | hint: `if VALUE == …` holds the value against any other"),
        ),
        (
            "match x { {a: 1} => 1; else => 1 }",
            format!("a record is nothing that a part fits: {fits} | hint: `if VALUE == …` holds the value against any other"),
        ),
        (
            "match x { f\"{n}\" => 1; else => 1 }",
            format!("a text with values is nothing that a part fits: {fits} | hint: `if VALUE == …` holds the value against any other"),
        ),
        (
            "match x { re\"a+\" => 1; else => 1 }",
            format!("a pattern is nothing that a part fits: {fits} | hint: `if VALUE matches re\"…\"` holds a text against a pattern"),
        ),
        (
            "1 + match n { 1 => 1; else => 2 }",
            "a `match` that is a part of another value stands in brackets | hint: `(match VALUE { … })`, or a `let` before it".into(),
        ),
        (
            "match (n) { 1 => 1; else => 2 }",
            "`{` after the end of an item | hint: `match` has no brackets around its value: `match c { … }`, and `let` gives a name to one that needs them".into(),
        ),
    ];
    let mut wrong = Vec::new();
    for (value, wanted) in rows {
        let told = told_of(value);
        let wanted = format!("syntax {wanted}");
        if !told.contains(&wanted) {
            wrong.push(format!("{value}\n{told:#?}\nand not {wanted}"));
        }
    }
    let among = "a part of a `match` among steps has a block, and no `=>`";
    let steps: &[(&str, String)] = &[
        (
            "added => echo c.path; else pass",
            format!("{among} | fix: {{ echo c.path }}"),
        ),
        (
            "added => { echo c.path }; else pass",
            format!("{among} | fix: "),
        ),
        ("added => pass; else pass", format!("{among} | fix: ")),
    ];
    for (parts, wanted) in steps {
        let all = told(&format!(
            "{HEAD}action case(c: change) {{\n  match c {{ {parts} }}\n}}\n"
        ));
        let is_right = all.len() == 1 && all[0].ends_with(&format!(" syntax {wanted}"));
        if !is_right {
            wrong.push(format!("{parts}\n{all:#?}\nand not {wanted}"));
        }
    }
    // Outside brackets the brace stands on the line of the value, as that of an `if` does.
    for value in [
        "match c\n{ added => 1; else => 1 }",
        "match\nc { added => 1; else => 1 }",
    ] {
        let all = told(&format!("{HEAD}let c = 1\nlet a = {value}\n"));
        if !all.iter().any(|one| one.contains(" syntax ")) {
            wrong.push(format!("{value}\n{all:#?}\nand not an error of the text"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}

/// The work of a file with many records and many `match`es has a bound.
#[test]
fn the_work_of_all_has_a_bound() {
    let records: String = (0..1_000)
        .map(|at| format!("record r{at} {{ kind: \"{at}\" }}\n"))
        .collect();
    let names: Vec<String> = (0..1_000).map(|at| format!("r{at}")).collect();
    let head = format!("{records}record a = {}\n", names.join(" | "));
    let many = |of: usize| {
        let one = |at: usize| {
            format!(
                "fn f{at}(v: a) = match v {{ r{} => 1; else => v.kind }}\n",
                at % 1_000
            )
        };
        format!("{head}{}", (0..of).map(one).collect::<String>())
    };
    let begun = Instant::now();
    assert_eq!(told(&many(400)), [""; 0]);
    let over = told(&many(4_000));
    assert_eq!(over.len(), 1, "{over:#?}");
    assert!(
        over[0].contains(" limit the `match`es of a file go through at most 1000000 records"),
        "{over:#?}"
    );
    assert!(begun.elapsed() < Duration::from_secs(60));
}

/// Files of half a million bytes that ask for the most work: each is read in seconds, and has
/// the finding that is named here.
#[test]
fn a_file_that_asks_for_much_work_is_read_in_time() {
    let records: String = (0..1_000)
        .map(|at| format!("record r{at} {{ kind: \"{at}\" }}\n"))
        .collect();
    let names: Vec<String> = (0..1_000).map(|at| format!("r{at}")).collect();
    let names = names.join(" | ");
    let head = format!("{records}record o {{ kind: \"o\" }}\nrecord a = {names}\n");
    let long = "t".repeat(200_000);
    let deep = ".x".repeat(100_000);
    let texts: Vec<String> = (0..30_000).map(|at| format!("\"{at}\"")).collect();
    let again = |what: &str, times: usize| vec![what; times].join(" | ");
    let rows = [
        (
            "a long text in each part",
            format!(
                "record l {{ kind: \"{long}\" }}\nrecord m {{ kind: \"m\" }}\nrecord a = l | m\nfn f(v: a) = match v {{ {} => 1; m => 2 }}\n",
                again("l", 50_000)
            ),
            " limit the `match`es of a file go through",
        ),
        (
            "a long text that has no part",
            format!(
                "fn f(v: \"{long}\" | \"m\") = [{}]\n",
                vec!["match v { \"m\" => 1 }"; 5_000].join(", ")
            ),
            " missing_case no part of this `match` has ",
        ),
        (
            "names that are no records of the value",
            format!(
                "{head}fn f(v: a) = match v {{ {} => 1; else => 2 }}\n",
                again("o", 100_000)
            ),
            " bad_kind `o` is no record of `a`",
        ),
        (
            "names that are never met",
            format!(
                "{head}fn f(v: a) = match v {{ r0 => 1; else => match v {{ {} => 1; else => 2 }} }}\n",
                again("r0", 100_000)
            ),
            " never_equal `r0` is never met here",
        ),
        (
            "an `else` that reads the value often",
            format!(
                "{head}fn f(v: a = none) = match v {{ r0 => 1; {} => 1; else => [{}] }}\n",
                again("7", 100_000),
                vec!["v"; 100_000].join(", ")
            ),
            " never_equal `7` is never met here",
        ),
        (
            "texts of a type, asked for again and again",
            format!(
                "fn f(v: {}) = [{}]\n",
                texts.join(" | "),
                vec!["match v { \"0\" => 1 }"; 10_000].join(", ")
            ),
            " limit the `match`es of a file go through",
        ),
        (
            "a deep value that many parts look at",
            format!(
                "action f(v: record) {{\n  let w = v\n  match w{deep} {{\n    1 {{ set w = v }}\n{}    else pass\n  }}\n}}\n",
                "    2 pass\n".repeat(20_000)
            ),
            " never_equal `2` is never met here",
        ),
        (
            "a deep value that is read in its part",
            format!("{head}fn f(v) = match v{deep} {{ r0 => v{deep}; else => 1 }}\n"),
            " bad_kind `r0` is a record, and nothing says",
        ),
        (
            "brackets that are never closed",
            "let a = match f(\n".repeat(20_000),
            " syntax ",
        ),
    ];
    for (what, source, says) in rows {
        assert!(source.len() < 1 << 20, "{what}: {}", source.len());
        let begun = Instant::now();
        let told = told(&source);
        let took = begun.elapsed();
        let longest = told.iter().map(String::len).max().unwrap_or(0);
        println!("{what}: {took:?}, {} findings, {longest}", told.len());
        assert!(
            told.iter().any(|one| one.contains(says)),
            "{what}: {:?}",
            told.first()
                .map(|one| one.chars().take(300).collect::<String>())
        );
        assert!(longest < 1_000, "{what}: a message of {longest} bytes");
        assert!(told.len() <= 101, "{what}: {} findings", told.len());
        assert!(took < Duration::from_secs(30), "{what}: {took:?}");
    }
}

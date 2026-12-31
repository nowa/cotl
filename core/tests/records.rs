//! Records that a file declares (RFC 0017, "The language: records that a file declares"):
//! what a declaration reads and what that gives, what fails and what the failure says, what
//! is counted, and what is told of a declaration before a run.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use cotl_core::tools::{load_of_any_kinds, same};
use cotl_core::{
    Ahead, Computed, Facts, Failure, FailureCode, Fallible, Files, Finding, Host, Loaded, Place,
    UseError, Used, Value, check_file, load,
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
struct Disk(BTreeMap<&'static str, String>);

impl Files for Disk {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        let text = self.0.get(path).ok_or("there is none")?;
        Ok(Used {
            name: format!("/lib/{path}"),
            text: text.clone(),
        })
    }
}

fn place(level: u8, more: &str) -> Host {
    let place =
        format!("{{\"place\": \"run\", \"level\": {level}, \"packs\": []{more}, \"calls\": 100}}");
    Host::new(Place::from_json(&place).expect("the place"), Vec::new()).expect("the host")
}

fn host() -> Host {
    place(3, "")
}

fn each_of(source: &str, loaded: Result<Loaded, Vec<Finding>>) -> Vec<Computed> {
    let loaded = loaded.unwrap_or_else(|findings| panic!("{source}\n{findings:#?}"));
    let names: Vec<String> = loaded.lets().map(str::to_owned).collect();
    let compute = |name: &String| loaded.compute_checked(name, &mut NoFacts, &Ahead(0));
    let all = names.iter().map(compute);
    all.map(|computed| computed.expect("a `let` of the file"))
        .collect()
}

fn lets(values: impl IntoIterator<Item = impl AsRef<str>>) -> String {
    let values = values.into_iter().enumerate();
    let lets = values.map(|(at, value)| format!("let value{at} = {}\n", value.as_ref()));
    lets.collect()
}

/// The findings of a file, each on a line: where, the code, the message, and what helps.
fn told_with(source: &str, disk: &mut Disk, level: u8) -> Vec<String> {
    let found = check_file(
        "records.cotl",
        source,
        &place(level, ", \"units\": 100000"),
        disk,
    );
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

fn told(source: &str) -> Vec<String> {
    told_with(source, &mut Disk::default(), 3)
}

const HEAD: &str = r#"
record release {
  tag_name: text,
  draft: bool = false,
  body: text = none,
  assets: [asset] = [],
}
record asset { name: text, size: int }
record all {
  any: any, kind: "a" | "b" = "b", "content-type": text = "x", n: num = 1.5, d: duration = -3s,
  b: bytes = x"00 ff", l: list = [1, "a", {b: none}], r: record = {}, w: words = ["a"],
  deep: [[int]] = [[1], []], one: asset = {size: 3, name: "n"}, more: [["a" | "b"]] = [],
}
record timed { at: time }
record lasting { took: duration }
record held { key: bytes }
fn size_of(r: release) = sum([a.size for a in r.assets])
fn named(r: release) = r
fn numbers(ns: [int], none_too: [int] = none) = [ns, none_too]
fn of_words(ws: [text]) = ws
fn at_of(w: timed) = w.at
fn may_be(a: asset = none) = a
fn filled(a: release = {tag_name: "v0"}) = a
"#;

/// Each value beside what it gives.
const GIVES: &[(&str, &str)] = &[
    (
        r#"release(json.parse("{\"tag_name\": \"v1\", \"draft\": true, \"id\": 7}"))"#,
        r#"{tag_name: "v1", draft: true, body: none, assets: []}"#,
    ),
    // What is there already stays, in the order of the declaration.
    (
        r#"keys(release({assets: [], body: "b", draft: false, tag_name: "v1"}))"#,
        r#"["tag_name", "draft", "body", "assets"]"#,
    ),
    // `none` is as a field that is not there.
    (
        r#"release({tag_name: "v1", draft: none, body: none, assets: none})"#,
        r#"{tag_name: "v1", draft: false, body: none, assets: []}"#,
    ),
    // The elements are read as well, and only those that change are made anew.
    (
        r#"release({tag_name: "v1", assets: [{name: "a", size: 1}, {size: 2, x: 1, name: "b"}, {name: "c", size: 3}]}).assets"#,
        r#"[{name: "a", size: 1}, {name: "b", size: 2}, {name: "c", size: 3}]"#,
    ),
    (r#"kind(asset({name: "a", size: 1}))"#, r#""record""#),
    (
        r#"asset({name: "a", size: 1}) == {name: "a", size: 1}"#,
        "true",
    ),
    (r#"release(release({tag_name: "v1"})).draft"#, "false"),
    // Every type, and the value of each where nothing is given.
    (
        "all({any: none})",
        r#"{any: none, kind: "b", "content-type": "x", n: 1.5, d: -3s, b: x"00ff", l: [1, "a", {b: none}], r: {}, w: ["a"], deep: [[1], []], one: {name: "n", size: 3}, more: []}"#,
    ),
    (
        r#"all({any: 1, kind: "a", n: 2, d: 5m, b: x"01", l: [], r: {x: 1}, w: [], deep: [[], [2]], more: [["b", "a"], []], "content-type": "t"})"#,
        r#"{any: 1, kind: "a", "content-type": "t", n: 2, d: 5m, b: x"01", l: [], r: {x: 1}, w: [], deep: [[], [2]], one: {name: "n", size: 3}, more: [["b", "a"], []]}"#,
    ),
    // What does not fit is what `??` takes.
    ("release(none) ?? 1", "1"),
    (r#"release(json.parse("[1, 2]")) ?? none"#, "none"),
    ("[release(x) ?? 0 for x in [1, {}]]", "[0, 0]"),
    // The type of a parameter reads what it is given.
    (
        r#"size_of({tag_name: "v", assets: [{name: "a", size: 1}, {name: "b", size: 2}]})"#,
        "3",
    ),
    (
        r#"named({tag_name: "v", x: 1})"#,
        r#"{tag_name: "v", draft: false, body: none, assets: []}"#,
    ),
    ("numbers([1, 2])", "[[1, 2], none]"),
    ("numbers([], none_too=[3])", "[[], [3]]"),
    ("numbers([], none_too=none)", "[[], none]"),
    (r#"of_words(["a"])"#, r#"["a"]"#),
    ("may_be()", "none"),
    ("may_be(none)", "none"),
    (
        r#"may_be({size: 1, name: "a", x: 2})"#,
        r#"{name: "a", size: 1}"#,
    ),
    (
        "filled()",
        r#"{tag_name: "v0", draft: false, body: none, assets: []}"#,
    ),
];

#[test]
fn a_declaration_gives_its_fields_and_no_others() {
    let values = GIVES.iter().flat_map(|(value, gives)| [value, gives]);
    let source = format!("{HEAD}{}", lets(values));
    let all = each_of(
        &source,
        load_of_any_kinds("records.cotl", &source, &host(), &mut Disk::default()),
    );
    for (both, (value, gives)) in all.chunks(2).zip(GIVES) {
        let [got, wanted] = both else {
            unreachable!("two for each row")
        };
        let of = |computed: &Computed| computed.value.clone().expect(value);
        let (got, wanted) = (of(got), of(wanted));
        assert!(same(&got, &wanted), "{value}\n{got:?}\nand not {gives}");
    }
}

/// Each value beside the code of its failure and what that says.
const FAILS: &[(&str, &str, &str)] = &[
    (
        "release(none)",
        "not_there",
        "`release` takes a record, and this is `none`",
    ),
    (
        "release([1])",
        "bad_input",
        "`release` takes a record, and this is a list",
    ),
    (
        "release({})",
        "bad_input",
        "`release` needs the field `tag_name`",
    ),
    (
        "release({tag_name: none})",
        "bad_input",
        "`release`: `tag_name` is `none`, and takes a text",
    ),
    (
        "release({tag_name: 1, draft: 2})",
        "bad_input",
        "`release`: `tag_name` is an int, and takes a text",
    ),
    (
        r#"release({tag_name: "v", assets: [{name: "a", size: 1}, {name: "b", size: "1"}]})"#,
        "bad_input",
        "`release`: `assets[1].size` is a text, and takes an int",
    ),
    (
        r#"release({tag_name: "v", assets: [{name: "a", size: 1.0}]})"#,
        "bad_input",
        "`release`: `assets[0].size` is a num, and takes an int",
    ),
    (
        r#"release({tag_name: "v", assets: [{name: "a"}]})"#,
        "bad_input",
        "`release`: `assets[0]` needs the field `size`",
    ),
    (
        r#"release({tag_name: "v", assets: {}})"#,
        "bad_input",
        "`release`: `assets` is a record, and takes a list",
    ),
    (
        r#"all({any: 1, "content-type": 1})"#,
        "bad_input",
        "`all`: `[\"content-type\"]` is an int, and takes a text",
    ),
    (
        r#"all({any: 1, kind: "c"})"#,
        "bad_input",
        "`all`: `kind` is another text than \"a\" or \"b\"",
    ),
    (
        r#"all({any: 1, w: ["a", 1]})"#,
        "bad_input",
        "`all`: `w[1]` is an int, and takes a text",
    ),
    // A parameter is given a value of the file, and nothing is said of JSON.
    (
        r#"at_of({at: "2026-12-31T00:00:00Z"})"#,
        "bad_arguments",
        "`w` of `at_of`: `at` is a text, and takes a time",
    ),
    (
        "all({any: 1, kind: 1})",
        "bad_input",
        "`all`: `kind` is an int, and takes a text",
    ),
    (
        r#"all({any: 1, more: [[], ["a", "c"]]})"#,
        "bad_input",
        "`all`: `more[1][1]` is another text than \"a\" or \"b\"",
    ),
    ("all({})", "bad_input", "`all` needs the field `any`"),
    (
        r#"timed({at: "2026-12-30T00:00:00Z"})"#,
        "bad_input",
        "`timed`: `at` is a text, and takes a time. JSON has no times: declare it `text`, and read it with `time.parse`",
    ),
    (
        "lasting({took: 3})",
        "bad_input",
        "`lasting`: `took` is an int, and takes a duration. JSON has no durations: declare it `num`, and multiply it by `1s`",
    ),
    (
        r#"held({key: "AA=="})"#,
        "bad_input",
        "`held`: `key` is a text, and takes bytes. JSON has no bytes: declare it `text`, and read it with `base64.decode`",
    ),
    // What a parameter is given and does not fit is an argument, which no `??` takes.
    (
        "size_of({}) ?? 1",
        "bad_arguments",
        "`r` of `size_of` needs the field `tag_name`",
    ),
    (
        r#"size_of({tag_name: "v", assets: [1]})"#,
        "bad_arguments",
        "`r` of `size_of`: `assets[0]` is an int, and takes a record",
    ),
    (
        "size_of(none)",
        "bad_arguments",
        "`r` of `size_of` takes a record, and this is `none`",
    ),
    (
        "numbers([1, none])",
        "bad_arguments",
        "`ns` of `numbers`: `[1]` is `none`, and takes an int",
    ),
    (
        "numbers([1], none_too=[\"a\"])",
        "bad_arguments",
        "`none_too` of `numbers`: `[0]` is a text, and takes an int",
    ),
    (
        "of_words([\"a\", 1])",
        "bad_arguments",
        "`ws` of `of_words`: `[1]` is an int, and takes a text",
    ),
];

#[test]
fn what_does_not_fit_fails_with_its_place() {
    for (value, code, message) in FAILS {
        // What is written wrongly is told before a run, and here it comes from a function.
        let argument = value.find('(').expect("a call") + 1;
        let end = value.rfind(')').expect("a call");
        let (first, rest) = match value[argument..end].find(", none_too=") {
            Some(at) => value[argument..end].split_at(at),
            None => (&value[argument..end], ""),
        };
        let rest = rest
            .replace("none_too=", "none_too=same(")
            .replace("\"]", "\"])");
        let source = format!(
            "{HEAD}fn same(x) = x\nlet value0 = {}same({first}){rest}{}\n",
            &value[..argument],
            &value[end..]
        );
        let loaded = load_of_any_kinds("records.cotl", &source, &host(), &mut Disk::default());
        let all = each_of(&source, loaded);
        let failure = all[0].value.as_ref().expect_err(value);
        assert_eq!(
            (failure.code.as_str(), &*failure.message),
            (*code, *message),
            "{value}"
        );
    }
}

/// What the text cannot be, or could not mean: a line, a column and a code for each.
#[test]
fn a_declaration_that_is_written_wrongly_is_told() {
    let types = "the types are text, int, num, duration, time, bytes, bool, list, words, record and any, a list of a type as `[text]`, texts with `|` between them as \"a\" | \"b\", and the records that a file declares";
    let rows: &[(&str, &[&str])] = &[
        // A comma is what stands between two fields.
        (
            "record a { b: int; c: int }",
            &["1:18 syntax the fields of a record have a comma between them | fix: ,"],
        ),
        (
            "record a {\n  b: int\n  c: text = \"x\"\n  d: any\n}",
            &[
                "2:6 syntax the fields of a record have a comma between them | fix: int,",
                "3:13 syntax the fields of a record have a comma between them | fix: \"x\",",
            ],
        ),
        // Of a name that is given twice the first is what the others read by.
        (
            "record a { b: int }\nrecord a { c: int }\nrecord d { x: a = {b: 1} }",
            &["2:8 syntax the name `a` is given twice in this file"],
        ),
        // The forms of other languages.
        (
            "struct a { b: string, c: boolean, d: number, e: float }",
            &[
                "1:1 syntax `struct` is `record` | fix: record",
                "1:15 syntax `string` is no type | fix: text",
                "1:26 syntax `boolean` is no type | fix: bool",
                "1:38 syntax `number` is no type | fix: num",
                "1:49 syntax `float` is no type | fix: num",
            ],
        ),
        (
            "record a { b: int[], c: list[text], d: list<a1>, e: [any] }\nrecord a1 { x: int }",
            &[
                "1:15 syntax a list of a type is written `[int]` | fix: [int]",
                "1:25 syntax a list of a type is written `[text]` | fix: [text]",
                "1:40 syntax a list of a type is written `[a1]` | fix: [a1]",
                "1:53 syntax `[any]` is a list of any elements, which is `list` | fix: list",
            ],
        ),
        (
            "record a { b?: int, c: int?, d: int | none, e: int | null, f?: int = 1 }",
            &[
                "1:13 syntax `b` may be left out where a value stands after `=` | fix: : int = none",
                "1:27 syntax `c` may be left out where a value stands after `=` | fix:  = none",
                "1:36 syntax `d` may be left out where a value stands after `=` | fix:  = none",
                "1:51 syntax `e` may be left out where a value stands after `=` | fix:  = none",
                "1:61 syntax `f` may be left out where a value stands after `=` | fix: : int",
            ],
        ),
        // Names.
        (
            "record text { a: int }",
            &["1:8 syntax `text` is a type of the language, and names no other"],
        ),
        (
            "record a { b: int, \"b\": text }",
            &["1:20 syntax two fields are named `b`"],
        ),
        (
            "record a { b: int }\nfn a(x) = x",
            &["2:4 syntax the name `a` is given twice in this file"],
        ),
        (
            "record a { }",
            &[
                "1:10 syntax a declared record has at least one field | hint: the type `record` takes a record with any fields",
            ],
        ),
        (
            "record a { b: relase }\nrecord release { c: int }",
            &["1:15 syntax `relase` is no type | nearest: release"],
        ),
        (
            "fn a(x: thing) = x",
            &[&format!("1:9 syntax `thing` is no type | hint: {types}")],
        ),
        // What stands after `=` is written out, and fits.
        (
            "record a { b: int = 1 + 1 }",
            &[
                "1:21 syntax the value after `=` of a field is written out | hint: a text, a number, a duration, bytes, `true`, `false`, `none`, or a list or a record of these",
            ],
        ),
        (
            "record a { c: texts, b: 1 }",
            &[
                "1:15 syntax `texts` is no type | nearest: text",
                &format!("1:25 syntax `1` is no type | hint: {types}"),
            ],
        ),
        (
            "record a { b: int = \"1\", c: [int] = [1, \"2\"], d: e = {} }\nrecord e { g: int }",
            &[
                "1:21 bad_arguments `b` of `a` takes an int, and this is a text",
                "1:37 bad_arguments `c` of `a`: `[1]` is a text, and takes an int",
                "1:54 bad_arguments `d` of `a` needs the field `g`",
            ],
        ),
        (
            "record a { b: e = {h: 1, g: 2}, c: [e] = [{g: 1}, {gg: 1, \"g\": 3}], d: record = {x: 1} }\nrecord e { g: int }",
            &[
                "1:20 no_field `e` declares no field `h`, and drops it | nearest: g",
                "1:52 no_field `e` declares no field `gg`, and drops it | nearest: g",
            ],
        ),
        (
            "record a { b: e = {g: {h: 1, i: 2}} }\nrecord e { g: f }\nrecord f { h: int }",
            &["1:30 no_field `f` declares no field `i`, and drops it | nearest: h"],
        ),
        // A name of the language is free, and the file then has its own.
        ("record len { a: int }\nlet x = len({a: 1}).a", &[]),
        // A record that holds itself, by any chain, once for each.
        (
            "record a { b: [b] }\nrecord b { c: [[c]] = [] }\nrecord c { a: a = none }\nrecord d { d: d }\nrecord e { a: a }",
            &[
                "1:8 cycle the record `a` holds itself: a → b → c → a | hint: a tree goes on in a field of the type `record` or `list`",
                "4:8 cycle the record `d` holds itself: d → d | hint: a tree goes on in a field of the type `record` or `list`",
            ],
        ),
        // The first of them in the text is named first, from wherever the chain was come to.
        // What else a record in it names is looked at.
        (
            "record e { c: c }\nrecord a { b: b }\nrecord b { c: c, d: x.y }\nrecord c { a: a }",
            &[
                "2:8 cycle the record `a` holds itself: a → b → c → a | hint: a tree goes on in a field of the type `record` or `list`",
                "3:21 syntax `x.y` is no type: no file is used as `x` | hint: `use \"FILE.cotl\" as x` at the head of the file",
            ],
        ),
        // How it is used.
        (
            "record a { b: int = 1, c: int = 2 }\nlet x = a(b=1, c=2)\nlet y = a()\nlet z = a({}, b=1)\nlet w = a",
            &[
                "2:9 bad_arguments `a` reads one value, which is written without a name | fix: a({b: 1, c: 2})",
                "3:9 bad_arguments `a` needs the value that it reads",
                "4:9 bad_arguments `a` reads one value, which is written without a name",
                "5:9 no_fact `a` is a function, and stands with its arguments: `a(…)` | hint: a function is no value: where a function of the language takes one, it is written there, as `by=x => VALUE`",
            ],
        ),
        (
            "record a { b: int }\nkeep x = a({b: 1})",
            &[
                "2:1 not_here the place `run` does not keep, and takes no `keep` | hint: a `let` gives a name that is computed where it is read",
                "2:10 not_here `a` is a record of the file, and the value of a `keep` names no fact and nothing of the file: it is what the kept value is before anything is set | hint: a rule or an action gives the kept value another value: `set NAME = VALUE`",
            ],
        ),
    ];
    let wrong = rows.iter().filter_map(|(source, wanted)| {
        let told = told(source);
        (told != *wanted).then(|| format!("{source}\n{told:#?}"))
    });
    let wrong: Vec<String> = wrong.collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}

/// A word with a dot behind it names a file, whatever the word is.
#[test]
fn a_used_file_gives_its_records() {
    let lib = "record window { from: int, size: size = {} }\nrecord size { w: int = 80 }\nrecord _own { a: int }\nfn wide(w: window) = w.size.w\nfn made(n: int) = window({from: n})";
    let mut disk = Disk(BTreeMap::from([
        ("time.cotl", lib.to_owned()),
        ("bad.cotl", "record a { b: thing }".to_owned()),
    ]));
    let source = "use \"time.cotl\" as time\nrecord page { w: time.window, more: [time.size] = [] }\n\
        fn f(w: time.window) = w.from\n\
        let value0 = page({w: {from: 1}, more: [{}]})\n\
        let value1 = f(time.window({from: 2, x: 1}))\n\
        let value2 = time.wide({from: 1, size: {w: 3}})\n\
        let value3 = time.made(4)\n\
        let value4 = {w: {from: 1, size: {w: 80}}, more: [{w: 80}]}\n\
        let value5 = {from: 4, size: {w: 80}}\n";
    let loaded = load("records.cotl", source, &host(), &mut disk);
    let all = each_of(source, loaded);
    let of = |at: usize| all[at].value.clone().expect("a value");
    assert!(same(&of(0), &of(4)) && same(&of(3), &of(5)), "{all:#?}");
    assert!(same(&of(1), &Value::Int(2)) && same(&of(2), &Value::Int(3)));

    let mut told = |rest: &str| {
        let source = format!("use \"time.cotl\" as t\n{rest}");
        told_with(&source, &mut disk, 3)
    };
    assert_eq!(
        told("record a { b: t._own }"),
        [
            "2:15 syntax `_own` is the own record of the file that `t` names, and is not taken from it"
        ]
    );
    assert_eq!(
        told("fn a(b: [t.windw]) = b"),
        ["2:10 syntax the file that `t` names declares no record `windw` | nearest: t.window"]
    );
    assert_eq!(
        told("let a = t.windw({})"),
        [
            "2:9 no_function the file that `t` names gives no function `windw` | nearest: t.window | nearest: t.wide"
        ]
    );
    assert_eq!(
        told("record a { b: u.window }"),
        [
            "2:15 syntax `u.window` is no type: no file is used as `u` | hint: `use \"FILE.cotl\" as u` at the head of the file"
        ]
    );
    // Of a file with an error it is told once, at the `use`.
    let source = "use \"bad.cotl\" as bad\nrecord c { a: bad.a }\nfn f(a: bad.a) = a";
    let found = told_with(source, &mut disk, 3);
    assert_eq!(found.len(), 1, "{found:#?}");
}

/// A declaration is of level 1, as a function is.
#[test]
fn a_declaration_is_of_every_level() {
    let source = "record a { b: int }\nfn f(x: a) = x.b\nexample f({b: 1}) gives 1\n";
    for level in 1..=3 {
        assert_eq!(
            told_with(source, &mut Disk::default(), level),
            [""; 0],
            "{level}"
        );
    }
}

/// A record counts its declared fields before one is looked at, and a list of a type its
/// elements; a value of another kind counts nothing.
#[test]
fn the_units_of_a_reading() {
    let head =
        format!("{HEAD}fn same(x) = x\nlet ten = [{{name: \"a\", size: 1}} for i in range(10)]\n");
    let ten = {
        let source = format!("{head}let value0 = [ten]\n");
        let loaded = load("records.cotl", &source, &host(), &mut Disk::default());
        each_of(&source, loaded)[1].units - 1
    };
    let used = |value: &str| {
        let source = format!("{head}let value0 = {value}\n");
        let loaded = load_of_any_kinds("records.cotl", &source, &host(), &mut Disk::default());
        let units = each_of(&source, loaded)[1].units;
        units - ten * value.matches("ten").count() as u64
    };
    // What the same use of a function that gives what it is given counts.
    let written = |value: &str| used(&format!("same({value})"));
    assert_eq!(
        used("asset(ten[0])") - written("ten[0]"),
        2,
        "two fields, whatever the value has"
    );
    assert_eq!(used("asset([])") - written("[]"), 0);
    assert_eq!(used("release({}) ?? 1") - used("same({}) ?? 1"), 4);
    // Four fields, ten elements, and two fields of each.
    assert_eq!(
        used("release({tag_name: \"\", assets: ten})") - written("{tag_name: \"\", assets: ten}"),
        4 + 10 + 10 * 2
    );
    // The first element does not fit, and the count is that of all of them.
    assert_eq!(
        used("numbers(ten) ?? 1").saturating_sub(used("same(ten) ?? 1")),
        10
    );
}

/// The fields that a declaration has are counted wherever a record is named, so that what a
/// text of a few lines reads has a bound, and a file of many lines is read in time.
#[test]
fn a_declaration_has_a_bound() {
    let ten = (0..10).map(|at| format!("f{at}: b"));
    let ten = ten.collect::<Vec<_>>().join(", ");
    let nine = (0..100).map(|at| format!("f{at}: int"));
    let nine = nine.collect::<Vec<_>>().join(", ");
    // Ten of a hundred and one each, and ten: a thousand and ten.
    let source = format!("record a {{ {ten} }}\nrecord b {{ {nine} }}");
    assert_eq!(
        told(&source),
        [
            "1:8 syntax `a` has 1010 fields, with those of the records that it names, and the most are 1000 | hint: a field of the type `record` or `list` takes what a declaration would go on with"
        ]
    );
    let source = source
        .replace(", f9: b", "")
        .replace(", f98: int, f99: int", "");
    assert_eq!(told(&source), [""; 0]);

    // A thousand are taken, and one more is not.
    let many = |of: usize| {
        let fields = (0..of).map(|at| format!("f{at}: int"));
        format!("record a {{ {} }}", fields.collect::<Vec<_>>().join(", "))
    };
    assert_eq!(told(&many(1_000)), [""; 0]);
    assert_eq!(told(&many(1_001)).len(), 1);

    // Each names the next twice: only the first few are held, and none is worked out more
    // than once.
    let chain = |of: usize| {
        let lines = (0..of).map(|at| format!("record r{at} {{ a: r{0}, b: r{0} }}\n", at + 1));
        lines.collect::<String>() + &format!("record r{of} {{ a: int }}\n")
    };
    let began = Instant::now();
    let found = told(&chain(4_000));
    assert!(
        began.elapsed() < Duration::from_secs(20),
        "{:?}",
        began.elapsed()
    );
    assert_eq!(found.len(), 1, "{found:#?}");

    let deep = |of: usize| format!("record a {{ b: {}int{} }}", "[".repeat(of), "]".repeat(of));
    assert_eq!(told(&deep(63)), [""; 0]);
    let found = told(&deep(64));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].contains("64"), "{found:#?}");
    // The type of a head is held to it with the record that it names.
    let head = |kind: &str| format!("{}\nfn f(x: {kind}) = x\n", deep(62));
    assert_eq!(told(&head("[a]")), [""; 0]);
    assert_eq!(
        told(&head("[[a]]")),
        ["2:9 syntax types stand more than 64 deep inside one another"]
    );
}

/// What stands behind a `=` in a declaration is held to the limits of the place, as the same
/// value in a `let` is while a file runs, and is told of at the value.
#[test]
fn the_values_of_a_declaration_are_held_to_the_limits() {
    let host = place(3, ", \"units\": 100000, \"limits\": {\"list\": 3}");
    let told = |source: &str| {
        let found = check_file("records.cotl", source, &host, &mut Disk::default());
        let shown = found.iter().map(|found| {
            let (line, column) = (found.start.line, found.start.column);
            format!("{line}:{column} {} {}", found.code.as_str(), found.message)
        });
        shown.collect::<Vec<_>>()
    };
    let four = "4 elements are over the limit of 3";
    let rows = [
        ("record a { b: list = [1, 2, 3] }", None),
        ("record a { b: list = [1, 2, 3, 4] }", Some(22)),
        ("record a { b: any = [[], [1, 2, 3, 4]] }", Some(21)),
        (
            "record a { b: record = {c: 1, d: 2, e: 3, f: 4} }",
            Some(24),
        ),
        (
            "record e { x: int = 0 }\nrecord a { b: [e] = [{}, {}, {}, {}] }",
            Some(21),
        ),
    ];
    for (source, column) in rows {
        // The field has a value, and is not told of where the record is used.
        let source = format!("{source}\nrecord c {{ d: a = {{}} }}\nlet v = a({{}}).b\n");
        let line = source.lines().count() - 2;
        let wanted = column.map(|column| {
            format!("{line}:{column} limit the value after `=` of `b` of `a`: {four}")
        });
        assert_eq!(told(&source), Vec::from_iter(wanted), "{source}");
    }
}

/// A few bytes of a text say a record of hundreds of fields. So what the values of the
/// declarations read has a bound for a file, and the first that passes it says so.
#[test]
fn what_the_values_of_the_declarations_read_has_a_bound() {
    let fields: Vec<String> = (0..300).map(|at| format!("f{at}: int = 0")).collect();
    let source = |of: usize| {
        let all = vec!["{}"; of].join(", ");
        format!(
            "record e {{ {} }}\nrecord a {{ b: [e] = [{all}], c: [e] = [{{}}, {{}}] }}\nrecord d {{ c: [e] = [{{}}, {{}}], d: int = \"\" }}\n",
            fields.join(", ")
        )
    };
    let misfit = "3:40 bad_arguments `d` of `d` takes an int, and this is a text";
    assert_eq!(told(&source(3_300)), [misfit]);
    assert_eq!(
        told(&source(3_330)),
        [
            "2:21 limit the values after `=` in the declarations of a file have at most 1000000 elements and fields, as their types read them, and with that of `b` of `a` these have more",
            misfit
        ]
    );
}

/// The nearest names of the fields that are not declared are looked for with the work that a
/// file has for that, and no more findings are made than a file may have.
#[test]
fn many_fields_that_nothing_declares_are_told_soon() {
    let long = |at: usize| format!("{}{at:04}", "abcdefgh".repeat(7));
    let fields: Vec<String> = (0..999)
        .map(|at| format!("{}: int = 0", long(at)))
        .collect();
    let keys: Vec<String> = (0..400)
        .map(|at| format!("{}x: 1", long(at + 5_000)))
        .collect();
    let read: Vec<String> = (0..1_500)
        .map(|at| format!("x.{}x", long(at + 5_000)))
        .collect();
    let source = format!(
        "record e {{ {} }}\nrecord a {{ b: e = {{{}}} }}\nfn f() = e({{{}}})\nfn g(x: e) = [{}]\n",
        fields.join(", "),
        keys.join(", "),
        keys.join(", "),
        read.join(", ")
    );
    let began = Instant::now();
    let found = told(&source);
    assert!(
        began.elapsed() < Duration::from_secs(20),
        "{:?}",
        began.elapsed()
    );
    // So many of each level, the error and the warning.
    assert_eq!(found.len(), 200);
    assert!(found.iter().all(|found| found.contains(" no_field ")));
}

/// A text with the fix of each of its findings put in, the last of them first.
fn fixed(source: &str) -> String {
    let mut found = check_file("a.cotl", source, &host(), &mut Disk::default());
    found.sort_by_key(|found| std::cmp::Reverse(found.bytes));
    let mut text = source.to_owned();
    for found in found {
        if let Some(fix) = found.fix {
            text.replace_range(found.bytes.0 as usize..found.bytes.1 as usize, &fix);
        }
    }
    text
}

/// Where a field or a parameter is written wrongly in two ways, what mends the one leaves
/// what mends the other.
#[test]
fn two_mends_of_one_field_go_together() {
    let rows = [
        (
            "record a { x: int?\n  y: int }",
            "record a { x: int = none,\n  y: int }",
        ),
        (
            "record a { x?: int\n  y: int }",
            "record a { x: int = none,\n  y: int }",
        ),
        (
            "record a { x: int | none\n  y: int }",
            "record a { x: int = none,\n  y: int }",
        ),
        ("record a { x?: int | none }", "record a { x: int = none }"),
        ("record a { x: int? | none }", "record a { x: int = none }"),
        ("record a { x?: int | none = 1 }", "record a { x: int = 1 }"),
        (
            "record a { x?: int | none\n y: int }",
            "record a { x: int = none,\n y: int }",
        ),
        ("fn f(x?: int | none) = x", "fn f(x: int = none) = x"),
    ];
    for (source, wanted) in rows {
        let text = fixed(source);
        assert_eq!(text, wanted, "{source}");
        assert_eq!(told(&text), [""; 0], "{source}");
    }
}

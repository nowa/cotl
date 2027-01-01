//! One of several records, `record NAME = A | B` (RFC 0017, "The language: one of several
//! records"): which record a value is read as, what a value that fits none of them is told,
//! what is counted, and what is told of a declaration and of the fields before a run.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use cotl_core::tools::{load_of_any_kinds, same};
use cotl_core::{
    Ahead, Computed, Facts, Failure, FailureCode, Fallible, Files, Host, Place, UseError, Used,
    Value, check_file,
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
    let place = r#"{"place": "run", "level": 3, "packs": [], "calls": 100, "units": 100000}"#;
    Host::new(Place::from_json(place).expect("the place"), Vec::new()).expect("the host")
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
    let loaded = load_of_any_kinds("one_of.cotl", source, &host(), &mut disk());
    let loaded = loaded.unwrap_or_else(|findings| panic!("{source}\n{findings:#?}"));
    let names: Vec<String> = loaded.lets().map(str::to_owned).collect();
    let compute = |name: &String| loaded.compute_checked(name, &mut NoFacts, &Ahead(0));
    let all = names.iter().map(compute);
    all.map(|computed| computed.expect("a `let` of the file"))
        .collect()
}

/// The findings of a file, each on a line: where, the code, the message, and what helps.
fn told(source: &str) -> Vec<String> {
    let found = check_file("one_of.cotl", source, &host(), &mut disk());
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

#[test]
fn a_value_is_read_as_the_record_that_its_tag_names() {
    let rows = [
        (
            r#"change({kind: "added", path: "a"})"#,
            r#"{kind: "added", path: "a", lines: 0}"#,
        ),
        // It has the fields of its record and no others, in their order.
        (
            r#"change({kind: "removed", path: "a", lines: 3, from: 1})"#,
            r#"{path: "a", kind: "removed"}"#,
        ),
        // A record may have several texts.
        (
            r#"change({kind: "gone", path: "a"})"#,
            r#"{path: "a", kind: "gone"}"#,
        ),
        // It gives what the record itself does.
        (
            r#"change({kind: "renamed", from: "a", to: "b", x: 1})"#,
            r#"renamed({kind: "renamed", from: "a", to: "b"})"#,
        ),
        // The last record with `text` takes what the others do not, and only that.
        (
            r#"wide({kind: "renamed", from: "a", at: 1})"#,
            r#"{kind: "renamed", at: 1}"#,
        ),
        (r#"wide({kind: ""})"#, r#"{kind: "", at: none}"#),
        (
            r#"wide({kind: "gone", path: "a", at: 1})"#,
            r#"{path: "a", kind: "gone"}"#,
        ),
        // Where a type stands.
        (
            r#"holds({of: {kind: "gone", path: "a", x: 1}, all: [{kind: "added", path: "b"}, {kind: "gone", path: "c"}]})"#,
            r#"{of: {path: "a", kind: "gone"}, all: [{kind: "added", path: "b", lines: 0}, {path: "c", kind: "gone"}], may: none, size: 1}"#,
        ),
        (
            r#"read("{\"path\": \"a\", \"kind\": \"added\"}")"#,
            r#"{kind: "added", path: "a", lines: 0}"#,
        ),
        // Of a file that is used, and of this one.
        (
            r#"far({kind: "moved", by: 3, path: "a"})"#,
            r#"{kind: "moved", by: 3}"#,
        ),
        (
            r#"far({kind: "added", path: "a"})"#,
            r#"added({kind: "added", path: "a"})"#,
        ),
        (r#"lib.way({kind: "still", by: 3})"#, r#"{kind: "still"}"#),
        (r#"lib.read("{\"kind\": \"still\"}")"#, r#"{kind: "still"}"#),
        // What fits fails for nothing that another record would have needed.
        (r#"[change({kind: "x"}) ?? 1, change(none) ?? 2]"#, "[1, 2]"),
    ];
    let mut source = HEAD.to_owned();
    for (at, (value, gives)) in rows.iter().enumerate() {
        source += &format!("let value{at} = {value}\nlet gives{at} = {gives}\n");
    }
    let all = each_of(&source);
    assert_eq!(all.len(), 2 * rows.len());
    for ((value, gives), got) in rows.iter().zip(all.chunks(2)) {
        let of = |computed: &Computed| computed.value.clone().expect(value);
        let (got, wanted) = (of(&got[0]), of(&got[1]));
        assert!(same(&got, &wanted), "{value}\n{got:?}\nand not {gives}");
    }
}

#[test]
fn what_no_record_takes_is_told_of_one_kind() {
    let long = format!("\"{}é\"", "a".repeat(200));
    let shown = format!(
        "`change`: `kind` is \"{}…, and takes \"added\", \"removed\", \"gone\" or \"renamed\"",
        "a".repeat(99)
    );
    let of_long = format!("change({{kind: {long}}})");
    let rows: &[(&str, &str, &str)] = &[
        (
            "change(none)",
            "not_there",
            "`change` takes a record, and this is `none`",
        ),
        (
            "change([1])",
            "bad_input",
            "`change` takes a record, and this is a list",
        ),
        (
            r#"change({path: "a", from: "b"})"#,
            "bad_input",
            "`change` needs the field `kind`",
        ),
        (
            "change({kind: none})",
            "bad_input",
            "`change`: `kind` is `none`, and takes a text",
        ),
        (
            "change({kind: 1})",
            "bad_input",
            "`change`: `kind` is an int, and takes a text",
        ),
        (
            r#"change({kind: "copied", path: "a"})"#,
            "bad_input",
            "`change`: `kind` is \"copied\", and takes \"added\", \"removed\", \"gone\" or \"renamed\"",
        ),
        (&of_long, "bad_input", &shown),
        // Of the record that the tag names, and of no other.
        (
            r#"change({kind: "renamed", path: "a", from: "b"})"#,
            "bad_input",
            "`change` needs the field `to`",
        ),
        (
            r#"change({kind: "gone", path: 1})"#,
            "bad_input",
            "`change`: `path` is an int, and takes a text",
        ),
        (
            r#"wide({kind: "copied", at: "a"})"#,
            "bad_input",
            "`wide`: `at` is a text, and takes a number",
        ),
        // The way to it.
        (
            r#"holds({of: {kind: "copied"}})"#,
            "bad_input",
            "`holds`: `of.kind` is \"copied\", and takes \"added\", \"removed\", \"gone\" or \"renamed\"",
        ),
        (
            r#"holds({of: {kind: "gone", path: ""}, all: [{kind: "gone", path: ""}, {}]})"#,
            "bad_input",
            "`holds`: `all[1]` needs the field `kind`",
        ),
    ];
    for (value, code, message) in rows {
        // What is written wrongly is told before a run, and here it comes from a function.
        let (of, given) = value.split_once('(').expect("a call");
        let source = format!("{HEAD}let value0 = {of}(same({given})\n");
        let all = each_of(&source);
        let failure = all[0].value.as_ref().expect_err(value);
        assert_eq!(
            (failure.code.as_str(), &*failure.message),
            (*code, *message),
            "{value}"
        );
    }
}

const NONE_TELLS: &str =
    "each record has a field of one name whose type is a text of its own, as `kind: \"added\"`";

#[test]
fn a_declaration_that_is_written_wrongly_is_told() {
    let a = "record a { kind: \"a\" }\nrecord b { kind: \"b\" }\n";
    let hint = NONE_TELLS;
    let rows: Vec<(String, Vec<String>)> = vec![
        (format!("{a}record c = a | b"), vec![]),
        // On lines of its own, and with a comma or a comment behind it.
        (format!("{a}record c =\n  a # One.\n  | b\n"), vec![]),
        (
            format!("{a}record c = a"),
            vec!["3:8 syntax `c` is one of two records or more, and this names one | hint: `record NAME = A | B`, or `record NAME = [TYPE]` for a list; one record is named by its own name".into()],
        ),
        (
            format!("{a}record c = a | b | a"),
            vec!["3:20 syntax `c` names `a` twice".into()],
        ),
        (
            format!("{a}record c = a | b\nrecord d = a | c"),
            vec!["4:16 syntax `c` is itself one of several records, and `d` names those that are declared with fields | hint: the records of `c`, in its place".into()],
        ),
        (
            format!("{a}record c = a | bb"),
            vec!["3:16 syntax `bb` is no type | nearest: b".into()],
        ),
        (
            format!("{a}record c = a | text"),
            vec!["3:16 syntax `c` is one of several declared records, and `text` is none | hint: `record NAME = A | B`, where `A` and `B` are declared with their fields, or `record NAME = [TYPE]` for a list".into()],
        ),
        (
            format!("{a}record c = {{ x: int }}"),
            vec!["3:10 syntax the fields of a record stand directly behind its name | fix: ".into()],
        ),
        // A text that one record names twice is its own all the same.
        (
            format!("{a}record d {{ kind: \"d\" | \"d\" }}\nrecord c = a | d\nlet v = c({{kind: \"d\"}})"),
            vec![],
        ),
        // What tells them apart.
        (
            format!("{a}record d {{ name: text }}\nrecord e {{ kind: int }}\nrecord c = a | d | b | e"),
            vec![format!("5:8 syntax no field tells the records of `c` apart: `d` has no field `kind`, `kind` of `e` is no written text | hint: {hint}")],
        ),
        (
            format!("{a}record d {{ kind: \"c\" | \"a\" }}\nrecord c = a | b | d"),
            vec![format!("4:8 syntax no field tells the records of `c` apart: a text of `kind` of `d` stands in a record before it | hint: {hint}")],
        ),
        (
            "record a { x: text }\nrecord b { y: int }\nrecord c = a | b".into(),
            vec![format!("3:8 syntax no field tells the records of `c` apart: none of them has one whose type is a written text | hint: {hint}")],
        ),
        (
            format!("{a}record o {{ kind: text }}\nrecord c = o | a"),
            vec![format!("4:8 syntax no field tells the records of `c` apart: `kind` of `o`, which stands first, takes every text | hint: {hint}")],
        ),
        // The field that is nearest to it is named, not the first.
        (
            "record a { x: \"1\", y: \"a\" }\nrecord b { y: \"b\" }\nrecord d { y: \"a\" }\nrecord c = a | b | d".into(),
            vec![format!("4:8 syntax no field tells the records of `c` apart: a text of `y` of `d` stands in a record before it | hint: {hint}")],
        ),
        // The first of them in the order of the first record, whatever stands before it.
        (
            "record a { x: \"1\", y: \"a\", z: \"a\" }\nrecord b { z: \"b\", y: \"b\", x: \"1\" }\nrecord c = a | b\nlet v = c({x: \"1\", y: \"b\", z: \"a\"})".into(),
            vec!["4:31 bad_arguments `c`: `z` is another text than \"b\"".into()],
        ),
        // One that names all its texts comes before one that does not.
        (
            "record a { x: \"1\", y: \"a\" }\nrecord b { x: text, y: \"b\" }\nrecord c = a | b\nlet v = c({x: \"1\", y: \"d\"})".into(),
            vec!["4:23 bad_arguments `c`: `y` is \"d\", and takes \"a\" or \"b\"".into()],
        ),
        (
            format!("{a}record d {{ kind: \"d\" = \"d\" }}\nrecord c = a | d"),
            vec!["4:8 syntax `kind` tells the records of `c` apart, and takes no value after `=`, as in `d`".into()],
        ),
        // One that takes the rest may have such a value neither.
        (
            format!("{a}record d {{ kind: text = \"d\" }}\nrecord c = a | d"),
            vec!["4:8 syntax `kind` tells the records of `c` apart, and takes no value after `=`, as in `d`".into()],
        ),
        // Those behind it are never read, and lack nothing.
        (
            format!("{a}record o {{ kind: text }}\nrecord d {{ x: int }}\nrecord c = a | o | d"),
            vec!["5:20 never_equal `d` is never read: `o` before it takes every text of `kind` | hint: the record that takes every text stands last".into()],
        ),
        (
            format!("{a}record o {{ kind: text }}\nrecord c = a | o | b | lib.still"),
            vec![
                "4:20 never_equal `b` is never read: `o` before it takes every text of `kind` | hint: the record that takes every text stands last".into(),
                "4:24 never_equal `lib.still` is never read: `o` before it takes every text of `kind` | hint: the record that takes every text stands last".into(),
            ],
        ),
        // A value after `=` is read by the record that its tag names.
        (
            format!("{a}record d {{ kind: \"d\", x: int = 1 }}\nrecord c = a | d\nrecord e {{ f: c = {{kind: \"d\", y: 2}}, g: [c] = [{{kind: \"a\"}}, {{kind: \"e\"}}], h: c = {{x: 1}} }}"),
            vec![
                "5:31 no_field `d` declares no field `y`, and drops it | nearest: x".into(),
                "5:47 bad_arguments `g` of `e`: `[1].kind` is \"e\", and takes \"a\" or \"d\"".into(),
                "5:82 bad_arguments `h` of `e` needs the field `kind`".into(),

            ],
        ),
        (
            format!("{a}record d {{ kind: \"d\", x: int = 1 }}\nrecord c = a | d\nrecord e {{ f: c = {{kind: \"d\"}} }}\nlet v = e({{}}).f.x + 1\nexample e({{}}) gives {{f: {{kind: \"d\", x: 1}}}}"),
            vec!["6:17 no_field `c` may be a record without a field `x`: `a` | hint: a part `d` of `match x` can read it, with `let x = e({}).f` before that".into()],
        ),
        // JSON has no times. Where one of them can be read from it, nothing is told.
        (
            format!("{a}record d {{ kind: \"d\", at: time }}\nrecord e {{ kind: \"e\", of: [d], to: d }}\nrecord c = d | e\nrecord f = a | d\nfn x(t) = c(json.parse(t))\nfn y(t) = f(json.parse(t))"),
            vec!["7:13 bad_arguments `c`: `at` is a bool, a number, a text, a list or a record, and takes a time | hint: JSON has no times: declare it `text`, and read it with `time.parse`".into()],
        ),
        // A record that holds itself through one of them.
        (
            "record a { kind: \"a\", of: c }\nrecord b { kind: \"b\" }\nrecord c = a | b".into(),
            vec!["1:8 cycle the record `a` holds itself: a → c → a | hint: a tree goes on in a field of the type `record` or `list`".into()],
        ),
        (
            "record a { kind: \"a\" }\nrecord c = a | lib.nothing | li.b".into(),
            vec![
                "2:16 syntax the file that `lib` names declares no record `nothing`".into(),
                "2:30 syntax `li.b` is no type: no file is used as `li` | hint: `use \"FILE.cotl\" as li` at the head of the file".into(),
            ],
        ),
    ];
    let mut wrong = Vec::new();
    for (source, wanted) in &rows {
        let source = if source.contains("lib.") {
            format!("use \"lib.cotl\" as lib\n{source}")
        } else {
            source.clone()
        };
        let mut told = told(&source);
        if source.starts_with("use ") {
            // The lines are counted without the one before them.
            for one in &mut told {
                let (line, rest) = one.split_once(':').expect("a line");
                let line: u32 = line.parse().expect("a number");
                *one = format!("{}:{rest}", line - 1);
            }
        }
        if told != *wanted {
            wrong.push(format!("{source}\n{told:#?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}

/// The findings of a value of a function whose parameters are of such types.
#[test]
fn what_is_known_of_a_field_before_a_run() {
    let cases: &[(&str, &[&str])] = &[
        // What each of them has.
        ("c.kind + \"a\"", &[]),
        ("f.kind + \"a\"", &[]),
        (
            "c.kind + 1",
            &[
                "bad_kind `+` takes two numbers, two texts, two lists or bytes on both sides, or a time or a duration and a duration: these are a text and an int | hint: `f\"…{VALUE}…\"` writes a value into a text, and `int(t)` reads a number from one",
            ],
        ),
        // It may be what it is in any of them.
        ("d.size + 1", &[]),
        ("d.size + \"a\"", &[]),
        // What one of them has, and what none has.
        (
            "c.path",
            &[
                "no_field `change` may be a record without a field `path`: `renamed` | hint: a part `added` of `match c` can read it",
            ],
        ),
        (
            "h.of.to",
            &[
                "no_field `change` may be a record without a field `to`: `added` and `removed` | hint: a part `renamed` of `match h.of` can read it",
            ],
        ),
        (
            "[c.lines for c in h.all]",
            &[
                "no_field `change` may be a record without a field `lines`: `removed` and `renamed` | hint: a part `added` of `match c` can read it",
            ],
        ),
        ("renamed(c).to", &[]),
        (
            "c.kinds",
            &["no_field `change` declares no field `kinds` | fix: kind | nearest: kind"],
        ),
        (
            "c.when",
            &[
                "no_field `change` declares no field `when` | hint: its fields are `kind`, `path`, `lines`, `from`, `to`",
            ],
        ),
        // Of two declarations a field that some have needs its own reading as well.
        (
            "(if t == \"a\" then c else f).path",
            &[
                "no_field `change` and `far` may be a record without a field `path`: `renamed`, `lib.moved` and `lib.still` | hint: `added((if t == \"a\" then c else f)).path` reads it as one that has it",
            ],
        ),
        (
            "c.kind ?? 1",
            &[
                "never_none the field `kind` of `change` always has a value, so what stands after `??` is never taken | hint: a field that may be `none` has `= none` behind its type, in the declaration of its record",
            ],
        ),
        ("h.may.kind ?? 1", &[]),
        // What is written is held to the record that its tag names.
        ("change({kind: \"added\", path: t})", &[]),
        ("change({kind: t, path: 1})", &[]),
        ("change({(t): 1})", &[]),
        ("wide({kind: \"new\"})", &[]),
        (
            "change({kind: \"copied\", path: 1})",
            &[
                "bad_arguments `change`: `kind` is \"copied\", and takes \"added\", \"removed\", \"gone\" or \"renamed\"",
            ],
        ),
        (
            "change({path: \"added\"})",
            &["bad_arguments `change` needs the field `kind`"],
        ),
        (
            "change({kind: len(t)})",
            &["bad_arguments `change`: `kind` is an int, and takes a text"],
        ),
        (
            "change({kind: \"added\", path: 1})",
            &["bad_arguments `change`: `path` is an int, and takes a text"],
        ),
        (
            "change({kind: \"added\"})",
            &["bad_arguments `change` needs the field `path`"],
        ),
        (
            "change({kind: \"removed\", path: t, lines: 1})",
            &["no_field `removed` declares no field `lines`, and drops it"],
        ),
        (
            "holds({of: {kind: \"copied\"}})",
            &[
                "bad_arguments `holds`: `of.kind` is \"copied\", and takes \"added\", \"removed\", \"gone\" or \"renamed\"",
            ],
        ),
        // The last of two with one name is the one that is read.
        ("change({kind: \"copied\", kind: \"added\", path: t})", &[]),
    ];
    let line = HEAD.lines().count() + 1;
    let mut wrong = Vec::new();
    for (value, wanted) in cases {
        let source = format!(
            "{HEAD}fn case(c: change, d: differ, f: far, h: holds, w: wide, t: text) = {value}\n"
        );
        let told = told(&source);
        let told: Vec<&str> = told
            .iter()
            .map(|one| {
                let (at, rest) = one.split_once(' ').expect("a place");
                assert!(at.starts_with(&format!("{line}:")), "{one}");
                rest
            })
            .collect();
        if told != *wanted {
            wrong.push(format!("{value}\n{told:#?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}

/// One for the look at the tag, and then what the record counts that is read.
#[test]
fn the_units_of_a_reading() {
    let used = |value: &str| {
        let all = each_of(&format!("{HEAD}let value0 = {value}\n"));
        all[0].units
    };
    let added = r#"{kind: "added", path: "a"}"#;
    assert_eq!(
        used(&format!("change({added})")) - used(&format!("added({added})")),
        1
    );
    // One that names none of them is told without going through the fields.
    let copied = r#"{kind: "copied"}"#;
    assert_eq!(
        used(&format!("change({copied}) ?? 1")) - used(&format!("same({copied}) ?? 1")),
        1
    );
}

/// The records count together, as those of the fields of one do, and a file has a bound for
/// all its declarations of the kind.
#[test]
fn a_declaration_has_a_bound() {
    let kinds = |of: usize| {
        let lines = (0..of).map(|at| format!("record r{at} {{ kind: \"{at}\" }}\n"));
        let names: Vec<String> = (0..of).map(|at| format!("r{at}")).collect();
        (lines.collect::<String>(), names.join(" | "))
    };
    let (records, names) = kinds(1_000);
    assert_eq!(told(&format!("{records}record a = {names}\n")), [""; 0]);
    let (more, more_names) = kinds(1_001);
    assert_eq!(
        told(&format!("{more}record a = {more_names}\n")),
        [
            "1002:8 syntax the records of `a` have 1001 fields, with those of the records that they name, and the most are 1000"
        ]
    );
    // A field of it counts them all, and is as deep as the deepest of them.
    assert_eq!(
        told(&format!(
            "{records}record a = {names}\nrecord b {{ of: a }}\n"
        )),
        [
            "1002:8 syntax `b` has 1001 fields, with those of the records that it names, and the most are 1000 | hint: a field of the type `record` or `list` takes what a declaration would go on with"
        ]
    );
    let deep = |of: usize| {
        format!(
            "record x {{ kind: \"x\" }}\nrecord y {{ kind: \"y\", of: {}int{} }}\nrecord a = x | y\nfn f(v: [a]) = v\n",
            "[".repeat(of),
            "]".repeat(of)
        )
    };
    assert_eq!(told(&deep(62)), [""; 0]);
    assert_eq!(
        told(&deep(63)),
        ["4:9 syntax types stand more than 64 deep inside one another"]
    );

    // A line of a few bytes for each: as many are taken as have the room, and the next one
    // says it for all.
    let fields = |of: &str| {
        let fields: Vec<String> = (0..499).map(|at| format!("f{at}: int")).collect();
        format!("record {of} {{ kind: \"{of}\", {} }}\n", fields.join(", "))
    };
    // Of 499 fields beside the tag, and a text of it.
    let taken = 100_000 / 1_002;
    let many = |of: usize| {
        let all = (0..of).map(|at| format!("record x{at} = a | b\n"));
        fields("a") + &fields("b") + &all.collect::<String>()
    };
    assert_eq!(told(&many(taken)), [""; 0]);
    let limit = |line: usize, of: &str| {
        format!(
            "{line}:8 limit the records that the declarations with `=` of a file name have at most 100000 fields and written texts together, and with those of `{of}` these have more"
        )
    };
    let began = Instant::now();
    assert_eq!(
        told(&many(40_000)),
        [limit(3 + taken, &format!("x{taken}"))]
    );
    // The texts of a field are gone through as the fields are.
    let texts: Vec<String> = (0..60_000).map(|at| format!("\"{at}\"")).collect();
    let source = format!(
        "record a {{ kind: {} }}\nrecord b {{ kind: \"b\" }}\nrecord c = a | b\nrecord d1 = a | b\nrecord d2 = a | b\n",
        texts.join(" | ")
    );
    assert_eq!(told(&source), [limit(4, "d1")]);
    let took = began.elapsed();
    assert!(took < Duration::from_secs(20), "{took:?}");
}

/// A field that is read very often is worked out once for a declaration.
#[test]
fn a_field_of_many_records_is_told_soon() {
    let records = (0..900).map(|at| format!("record r{at} {{ kind: \"{at}\" }}\n"));
    let names: Vec<String> = (0..900).map(|at| format!("r{at}")).collect();
    let reads = vec!["v.kind"; 60_000].join(", ");
    let source = format!(
        "{}record a = {}\nfn f(v: a) = [{reads}]\n",
        records.collect::<String>(),
        names.join(" | ")
    );
    let began = Instant::now();
    assert_eq!(told(&source), [""; 0]);
    let took = began.elapsed();
    assert!(took < Duration::from_secs(20), "{took:?}");
}

//! What is told of a declared record before a run (RFC 0017, "The language: kinds known
//! ahead").

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use cotl_core::{Files, Host, Place, UseError, Used, check_file};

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

const PLACE: &str = r#"{"place": "run", "level": 3, "packs": [], "calls": 100, "units": 100000}"#;

/// The declarations of every case, on lines of their own before it.
const BEFORE: &str = r#"use "lib.cotl" as lib
record release { tag_name: text, draft: bool, body: text = none, assets: [asset] = [], by: person = none }
record asset { name: text, size: int, state: "new" | "old" = "new", more: any = 1, "a b": int = 0 }
record person { name: text, home: record = {} }
record dated { at: time, for: duration, rows: [[int]] = [] }
record holds { one: dated }
record many { all: [dated], names: [[text]] = [] }
record late { at: time = none, of: [dated] = [] }
record stamped { name: text, at: time }
record broad { a: int, b: int, c: int, d: int, e: int, f: int, g: int, h: int, i: int, j: int, k: int, l: int, m: int }
record dozen { a: int, b: int, c: int, d: int, e: int, f: int, g: int, h: int, i: int, j: int, k: int, l: int }
fn newest(rs: [release]) = max(rs, by=x => x.tag_name)
fn read(t) = release(json.parse(t))
fn may(t) = read(t) ?? none
fn maybe(r: person = none) = r
"#;

const LIB: &str = "record window { width: int }\nfn first(t) = window(json.parse(t))\nfn wide(w: window) = w.width\n";

/// The findings of a value of a function whose head is `(x, r: release, a: [asset])`: the
/// column in the value, the code and the message, and what helps.
fn told(value: &str) -> Vec<String> {
    let head = "fn case(x, r: release, a: [asset], t: text) = ";
    let text = match value.strip_prefix("steps ") {
        Some(steps) => {
            format!("{BEFORE}fn case(x, r: release, a: [asset], t: text) {{ {steps} }}\n")
        }
        None => format!("{BEFORE}{head}{value}\n"),
    };
    let host = Host::new(Place::from_json(PLACE).expect("the place"), Vec::new());
    let mut disk = Disk([("lib.cotl", LIB)].into_iter().collect());
    let found = check_file("case.cotl", &text, &host.expect("the host"), &mut disk);
    let line = BEFORE.lines().count() as u32 + 1;
    let shown = found.iter().map(|finding| {
        assert_eq!(finding.start.line, line, "{value}\n{finding:#?}");
        let span = finding.bytes.0 as usize..finding.bytes.1 as usize;
        let mut shown = format!(
            "{} at `{}`: {}",
            finding.code.as_str(),
            &text[span],
            finding.message
        );
        if let Some(hint) = &finding.hint {
            shown.push_str(&format!(" | {hint}"));
        }
        if !finding.nearest.is_empty() {
            shown.push_str(&format!(" | nearest {}", finding.nearest.join(", ")));
        }
        if let Some(fix) = &finding.fix {
            shown.push_str(&format!(" | fix {fix}"));
        }
        shown
    });
    shown.collect()
}

/// A value, and what is told of it.
const CASES: &[(&str, &[&str])] = &[
    (
        "r.tagname",
        &[
            "no_field at `tagname`: `release` declares no field `tagname` | nearest tag_name | fix tag_name",
        ],
    ),
    ("r.tag_name", &[]),
    (
        r#"r["tagname"]"#,
        &[
            r#"no_field at `"tagname"`: `release` declares no field `tagname` | nearest tag_name | fix "tag_name""#,
        ],
    ),
    (
        "r.nothing_like_it",
        &[
            "no_field at `nothing_like_it`: `release` declares no field `nothing_like_it` | its fields are `tag_name`, `draft`, `body`, `assets`, `by`",
        ],
    ),
    (
        r#"r.tagname ?? """#,
        &[
            "no_field at `tagname`: `release` declares no field `tagname` | nearest tag_name | fix tag_name",
        ],
    ),
    (
        "read(t).drafts",
        &["no_field at `drafts`: `release` declares no field `drafts` | nearest draft | fix draft"],
    ),
    (
        r#"may(t).tagname ?? """#,
        &[
            "no_field at `tagname`: `release` declares no field `tagname` | nearest tag_name | fix tag_name",
        ],
    ),
    (
        r#"(release(x) ?? none).tagname ?? """#,
        &[
            "no_field at `tagname`: `release` declares no field `tagname` | nearest tag_name | fix tag_name",
        ],
    ),
    (r#"(release(x) ?? {}).tagname ?? """#, &[]),
    (
        "r.assets[0].nme",
        &["no_field at `nme`: `asset` declares no field `nme` | nearest name | fix name"],
    ),
    (
        "[q.nme for q in r.assets]",
        &["no_field at `nme`: `asset` declares no field `nme` | nearest name | fix name"],
    ),
    (
        "[q.name for q in a where q.siz > 1]",
        &["no_field at `siz`: `asset` declares no field `siz` | nearest size | fix size"],
    ),
    (
        "newest([r]).tagname",
        &[
            "no_field at `tagname`: `release` declares no field `tagname` | nearest tag_name | fix tag_name",
        ],
    ),
    (
        "sort(a, by=q => q.sise)[0].name",
        &["no_field at `sise`: `asset` declares no field `sise` | nearest size | fix size"],
    ),
    (
        "slice(a, 1)[0].nme",
        &["no_field at `nme`: `asset` declares no field `nme` | nearest name | fix name"],
    ),
    (
        r#"first q in a where q.nme == """#,
        &["no_field at `nme`: `asset` declares no field `nme` | nearest name | fix name"],
    ),
    (
        r#"(first q in a where q.name == "").nme"#,
        &["no_field at `nme`: `asset` declares no field `nme` | nearest name | fix name"],
    ),
    (
        "[release(q) for q in json.parse(t)][0].tagname",
        &[
            "no_field at `tagname`: `release` declares no field `tagname` | nearest tag_name | fix tag_name",
        ],
    ),
    (
        "([release(q) for q in json.parse(t)] + [r])[0].tagname",
        &[
            "no_field at `tagname`: `release` declares no field `tagname` | nearest tag_name | fix tag_name",
        ],
    ),
    ("(if x then r else a[0]).size", &[]),
    (
        "(if x then r else a[0]).sizes",
        &[
            "no_field at `sizes`: none of `release` and `asset` declares a field `sizes` | nearest size | fix size",
        ],
    ),
    ("(if x then r else {}).sizes", &[]),
    ("merge(r, {q: 1}).tagname", &[]),
    (r#"without(r, ["draft"]).draft"#, &[]),
    (
        "lib.first(t).widht",
        &["no_field at `widht`: `window` declares no field `widht` | nearest width | fix width"],
    ),
    (
        "lib.window({widht: 1})",
        &[
            "bad_arguments at `{widht: 1}`: `window` needs the field `width`",
            "no_field at `widht`: `window` declares no field `widht`, and drops it | nearest width",
        ],
    ),
    (
        "r.by.nme",
        &["no_field at `nme`: `person` declares no field `nme` | nearest name | fix name"],
    ),
    ("r.by.home.anything", &[]),
    (
        "r.at.more.x",
        &[
            "no_field at `at`: `release` declares no field `at` | its fields are `tag_name`, `draft`, `body`, `assets`, `by`",
        ],
    ),
    ("a[0].more.x", &[]),
    ("steps let q = r; set q.other = 1; return q.oter", &[]),
    (
        "steps let q = r; if x { set q = a[0] }; return q.oter",
        &[
            "no_field at `oter`: none of `release` and `asset` declares a field `oter` | its fields are `tag_name`, `draft`, `body`, `assets`, `by`, `name`, `size`, `state`, `more`, `a b`",
        ],
    ),
    (
        r#"steps for q in a { if q.nme == "" { return q } }; return none"#,
        &["no_field at `nme`: `asset` declares no field `nme` | nearest name | fix name"],
    ),
    (
        r#"r.tag_name ?? """#,
        &[
            "never_none at `??`: the field `tag_name` of `release` always has a value, so what stands after `??` is never taken | a field that may be `none` has `= none` behind its type, in the declaration of its record",
        ],
    ),
    (r#"r.body ?? """#, &[]),
    (r#"r.by ?? """#, &[]),
    (r#"r.by.name ?? """#, &[]),
    (r#"read(t).tag_name ?? """#, &[]),
    (r#"may(t).tag_name ?? """#, &[]),
    ("a[0].size ?? 0", &[]),
    (
        r#"steps let q = release(x); return q.tag_name ?? """#,
        &[
            "never_none at `??`: the field `tag_name` of `release` always has a value, so what stands after `??` is never taken | a field that may be `none` has `= none` behind its type, in the declaration of its record",
        ],
    ),
    (
        r#"steps let q = release(x) ?? none; return q.tag_name ?? """#,
        &[],
    ),
    (
        "[q.size ?? 0 for q in a]",
        &[
            "never_none at `??`: the field `size` of `asset` always has a value, so what stands after `??` is never taken | a field that may be `none` has `= none` behind its type, in the declaration of its record",
        ],
    ),
    (
        "[q.more ?? 0 for q in a]",
        &[
            "never_none at `??`: the field `more` of `asset` always has a value, so what stands after `??` is never taken | a field that may be `none` has `= none` behind its type, in the declaration of its record",
        ],
    ),
    (
        "steps for q in a { if q.size > 0 ?? 1 { return q } }; return none",
        &[
            "never_none at `??`: `0` always has a value, so what stands after `??` is never taken | `??` is read before a comparison, so `a > 0 ?? 1` is `a > (0 ?? 1)`: round brackets go round what may be `none` and its `??`",
        ],
    ),
    (
        "release({})",
        &["bad_arguments at `{}`: `release` needs the field `tag_name`"],
    ),
    (
        "release({tag_name: 1, draft: false})",
        &["bad_arguments at `1`: `release`: `tag_name` is an int, and takes a text"],
    ),
    (
        "release({tag_name: none, draft: false})",
        &["bad_arguments at `none`: `release`: `tag_name` is `none`, and takes a text"],
    ),
    (
        r#"release({tag_name: "", draft: false, body: none, by: {name: 1}})"#,
        &["bad_arguments at `1`: `release`: `by.name` is an int, and takes a text"],
    ),
    (
        r#"release({tag_name: "", draft: false, assets: [{name: "", size: "3"}, {name: ""}]})"#,
        &[
            r#"bad_arguments at `"3"`: `release`: `assets[0].size` is a text, and takes an int"#,
            r#"bad_arguments at `{name: ""}`: `release`: `assets[1]` needs the field `size`"#,
        ],
    ),
    (
        r#"release({tag_name: "", draft: false, assets: [1]})"#,
        &["bad_arguments at `1`: `release`: `assets[0]` is an int, and takes a record"],
    ),
    (
        r#"release({tag_name: "", draft: false, assets: x, dreft: 1, # c
})"#,
        &["no_field at `dreft`: `release` declares no field `dreft`, and drops it | nearest draft"],
    ),
    (r#"release({tag_name: "", (t): false})"#, &[]),
    (
        r#"newest([{tag_name: ""}])"#,
        &[r#"bad_arguments at `{tag_name: ""}`: `rs` of `newest`: `[0]` needs the field `draft`"#],
    ),
    (
        "newest([3])",
        &[
            "bad_arguments at `3`: an element of `rs` of `newest` takes a record, and this is an int",
        ],
    ),
    (
        "newest([r, t])",
        &[
            "bad_arguments at `[r, t]`: an element of `rs` of `newest` takes a record, and one of this list is a text",
        ],
    ),
    (
        "release(t)",
        &[
            "bad_arguments at `t`: `release` takes a record, and this is a text | `release(json.parse(t))` reads it from JSON",
        ],
    ),
    (
        "release(3)",
        &["bad_arguments at `3`: `release` takes a record, and this is an int"],
    ),
    (
        "release([])",
        &["bad_arguments at `[]`: `release` takes a record, and this is a list"],
    ),
    (
        "release(none)",
        &["bad_arguments at `none`: `release` takes a record, and this is `none`"],
    ),
    (
        r#"release("{}")"#,
        &[
            r#"bad_arguments at `"{}"`: `release` takes a record, and this is a text | `release(json.parse("{}"))` reads it from JSON"#,
        ],
    ),
    (
        "dated(json.parse(t))",
        &[
            "bad_arguments at `json.parse(t)`: `dated`: `at` is a bool, a number, a text, a list or a record, and takes a time | JSON has no times: declare it `text`, and read it with `time.parse`",
        ],
    ),
    (
        "holds(json.parse(t))",
        &[
            "bad_arguments at `json.parse(t)`: `holds`: `one.at` is a bool, a number, a text, a list or a record, and takes a time | JSON has no times: declare it `text`, and read it with `time.parse`",
        ],
    ),
    ("many(json.parse(t))", &[]),
    (
        "[dated(q) for q in json.parse(t).all]",
        &[
            "bad_arguments at `q`: `dated`: `at` is a bool, a number, a text, a list or a record, and takes a time | JSON has no times: declare it `text`, and read it with `time.parse`",
        ],
    ),
    (
        "dated({at: json.parse(t).at, for: 5m})",
        &[
            "bad_arguments at `json.parse(t).at`: `dated`: `at` is a bool, a number, a text, a list or a record, and takes a time",
        ],
    ),
    (
        r#"dated({at: time.parse(t), for: 5m, rows: [[1], ["a"]]})"#,
        &[r#"bad_arguments at `"a"`: `dated`: `rows[1][0]` is a text, and takes an int"#],
    ),
    (
        "time.text(json.parse(t).at)",
        &[
            "bad_arguments at `json.parse(t).at`: `time` of `time.text` takes a time, and this is a bool, a number, a text, a list or a record",
        ],
    ),
    (
        "json.parse(t).at + 5m",
        &[
            "bad_kind at `json.parse(t).at + 5m`: `+` takes two numbers, two texts, two lists or bytes on both sides, or a time or a duration and a duration: these are a bool, a number, a text, a list or a record and a duration",
        ],
    ),
    (
        r#"asset({name: "", size: 1, state: "newer"})"#,
        &[r#"bad_arguments at `"newer"`: `asset`: `state` is another text than "new" or "old""#],
    ),
    (
        r#"asset({name: "", size: 1, state: 1})"#,
        &["bad_arguments at `1`: `asset`: `state` is an int, and takes a text"],
    ),
    (
        r#"asset({name: "", size: 1, "a c": 1})"#,
        &[r#"no_field at `"a c"`: `asset` declares no field `a c`, and drops it | nearest a b"#],
    ),
    (
        r#"a[0]["a c"]"#,
        &[r#"no_field at `"a c"`: `asset` declares no field `a c` | nearest a b | fix "a b""#],
    ),
    (
        "min(a, by=q => q.size).nme",
        &["no_field at `nme`: `asset` declares no field `nme` | nearest name | fix name"],
    ),
    (
        "unique(a)[0].nme",
        &["no_field at `nme`: `asset` declares no field `nme` | nearest name | fix name"],
    ),
    (
        "group(a, by=q => q.nme)",
        &["no_field at `nme`: `asset` declares no field `nme` | nearest name | fix name"],
    ),
    (
        r#"sort(["a"], by=q => q.b)"#,
        &[
            "bad_kind at `q.b`: a record has fields by their names, and a list, a text and bytes have places by whole numbers: a text was asked for a text",
        ],
    ),
    (
        "release(json.parse(t) ?? none).by.nme",
        &["no_field at `nme`: `person` declares no field `nme` | nearest name | fix name"],
    ),
    ("[q.nme for q in json.parse(t)]", &[]),
    (
        "steps let q = json.parse(t); return release(q).tagname",
        &[
            "no_field at `tagname`: `release` declares no field `tagname` | nearest tag_name | fix tag_name",
        ],
    ),
    (
        r#"steps let q = [1]; if x { set q = none }; return sum(q ?? ["a"])"#,
        &[],
    ),
    ("dated(if x then json.parse(t) else {at: 1, for: 1s})", &[]),
    (
        r#"lib.wide({width: "1"})"#,
        &[r#"bad_arguments at `"1"`: `w` of `wide`: `width` is a text, and takes an int"#],
    ),
    ("lib.wide(r)", &[]),
    ("release(merge(r, {dreft: 1}))", &[]),
    (
        r#"release({"tag_name": f"{[1, 2]}", draft: true, "dreft": {a: 1, b: [2]}})"#,
        &[
            r#"bad_kind at `[1, 2]`: a text with values takes none that is not written as text, and this is a list | `json.text(x)` writes a list or a record, and `join(xs, ", ")` the elements of a list"#,
            r#"no_field at `"dreft"`: `release` declares no field `dreft`, and drops it | nearest draft"#,
        ],
    ),
    (
        "release({tag_name: {a: 1, b: [2, 3]}, dreft: 1, draft: true})",
        &[
            "bad_arguments at `{a: 1, b: [2, 3]}`: `release`: `tag_name` is a record, and takes a text",
            "no_field at `dreft`: `release` declares no field `dreft`, and drops it | nearest draft",
        ],
    ),
    (r#"person({name: "", home: {any: 1}})"#, &[]),
    ("json.parse(t).a.b[0].c + 1", &[]),
    // The names of a record stand in its own bracket, and those further in are of others.
    (
        r#"release({tag_name: "", draft: false, assets: [{name: "", size: 1}, {name: "", size: 2}], by: {name: "", home: {a: 1, b: 2}}, dreft: 1})"#,
        &["no_field at `dreft`: `release` declares no field `dreft`, and drops it | nearest draft"],
    ),
    (
        r#"release({tag_name: "", draft: false, assets: [{name: "", size: 1, state: "newer"}]})"#,
        &[
            r#"bad_arguments at `"newer"`: `release`: `assets[0].state` is another text than "new" or "old""#,
        ],
    ),
    // A list that is known to be empty says nothing of what another one holds.
    (
        "(if x then [] else many(x).all)[0].q",
        &["no_field at `q`: `dated` declares no field `q` | its fields are `at`, `for`, `rows`"],
    ),
    (
        "(if x then many(x).all else [])[0].q",
        &["no_field at `q`: `dated` declares no field `q` | its fields are `at`, `for`, `rows`"],
    ),
    (
        "(if x then [] else r).tagname",
        &[
            "no_field at `tagname`: `release` declares no field `tagname` | nearest tag_name | fix tag_name",
        ],
    ),
    (
        "(if x then r else []).tagname",
        &[
            "no_field at `tagname`: `release` declares no field `tagname` | nearest tag_name | fix tag_name",
        ],
    ),
    // The way to what JSON has not begins where the value stands that is written.
    (
        "many({all: [json.parse(t)]})",
        &[
            "bad_arguments at `json.parse(t)`: `many`: `all[0].at` is a bool, a number, a text, a list or a record, and takes a time | JSON has no times: declare it `text`, and read it with `time.parse`",
        ],
    ),
    // A parameter that may be left out takes a `none` that is written.
    ("maybe(none)", &[]),
    ("maybe(person({name: t}))", &[]),
    // A name that is no word is said, and is no fix behind a dot.
    (
        "a[0].a_b",
        &["no_field at `a_b`: `asset` declares no field `a_b` | nearest a b"],
    ),
    // A field of both records is named once.
    (
        "(if x then a[0] else person(x)).nothing_like_it",
        &[
            "no_field at `nothing_like_it`: none of `person` and `asset` declares a field `nothing_like_it` | its fields are `name`, `home`, `size`, `state`, `more`, `a b`",
        ],
    ),
    (
        "broad(x).nothing_like_it",
        &[
            "no_field at `nothing_like_it`: `broad` declares no field `nothing_like_it` | its fields are `a`, `b`, `c`, `d`, `e`, `f`, `g`, `h`, `i`, `j`, `k`, `l`, …",
        ],
    ),
    (
        "dozen(x).nothing_like_it",
        &[
            "no_field at `nothing_like_it`: `dozen` declares no field `nothing_like_it` | its fields are `a`, `b`, `c`, `d`, `e`, `f`, `g`, `h`, `i`, `j`, `k`, `l`",
        ],
    ),
    // A long text is not written into the hint.
    (
        r#"release("xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx")"#,
        &[
            r#"bad_arguments at `"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"`: `release` takes a record, and this is a text | `release(json.parse("xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"))` reads it from JSON"#,
        ],
    ),
    (
        r#"release("xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx")"#,
        &[
            r#"bad_arguments at `"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"`: `release` takes a record, and this is a text | `release(json.parse(t))` reads a text of JSON"#,
        ],
    ),
    // One type of a list is one, however often it is read.
    (
        "(if x then dated(x).rows else if x then dated(x).rows else if x then dated(x).rows else dated(x).rows)[0][0].q",
        &[
            "bad_kind at `(if x then dated(x).rows else if x then dated(x).rows else if x then dated(x).rows else dated(x).rows)[0][0].q`: a record has fields by their names, and a list, a text and bytes have places by whole numbers: an int was asked for a text",
        ],
    ),
    (
        "(if x then dated(x).rows else many(x).names)[0][0].q",
        &[
            "bad_kind at `(if x then dated(x).rows else many(x).names)[0][0].q`: a record has fields by their names, and a list, a text and bytes have places by whole numbers: an int or a text was asked for a text",
        ],
    ),
    (
        "a[0].state * 2",
        &[
            "bad_kind at `a[0].state * 2`: `*` takes two numbers, or a duration and a number: these are a text and an int",
        ],
    ),
    (r#"(if x then r[t] else "a") * 2"#, &[]),
    ("(if x then r else json.parse(t)).tagname", &[]),
    ("(if x then r else time.parse(t)).year", &[]),
    ("late(json.parse(t))", &[]),
    // What may be `none` fits where `none` is taken beside the type, and is told of nowhere
    // else than where nothing of it fits.
    ("maybe(if x then 1 else none)", &[]),
    (
        "maybe(if x then 1 else \"a\")",
        &[
            "bad_arguments at `if x then 1 else \"a\"`: `r` of `maybe` takes a record or none, and this is an int or a text",
        ],
    ),
    (
        "release({tag_name: \"v\", draft: true, body: if x then 1 else none})",
        &[],
    ),
    (
        "release({draft: true, tag_name: if x then 1 else none})",
        &[
            "bad_arguments at `if x then 1 else none`: `release`: `tag_name` is an int, and takes a text",
        ],
    ),
    ("late({at: json.parse(t)})", &[]),
    ("late({at: none, of: none})", &[]),
    // Of two fields with one name the record has the last, and one whose name is computed may
    // be either.
    ("asset({name: 1, size: 1, name: \"a\"})", &[]),
    (
        "asset({name: \"a\", size: 1, name: 1})",
        &["bad_arguments at `1`: `asset`: `name` is an int, and takes a text"],
    ),
    ("asset({name: 1, size: 1, (t): \"a\"})", &[]),
    ("asset({(t): 1, name: 1, size: 1, (t): \"a\"})", &[]),
    (
        "newest(if x then 1 else none)",
        &[
            "bad_arguments at `if x then 1 else none`: `rs` of `newest` takes a list, and this is an int",
        ],
    ),
    (
        "asset({(t): \"a\", size: 1, name: 1})",
        &["bad_arguments at `1`: `asset`: `name` is an int, and takes a text"],
    ),
    (
        "stamped(json.parse(t))",
        &[
            "bad_arguments at `json.parse(t)`: `stamped`: `at` is a bool, a number, a text, a list or a record, and takes a time | JSON has no times: declare it `text`, and read it with `time.parse`",
        ],
    ),
];

#[test]
fn what_a_declaration_says_is_known_before_a_run() {
    for (value, wanted) in CASES {
        assert_eq!(told(value), *wanted, "{value}");
    }
}

/// Where the names of a written record stand is looked for once, not for each that is not
/// declared: 4,000 of them took 22 s so, in a program that is not optimized.
#[test]
fn many_fields_that_are_not_declared_are_told_soon() {
    let fields: Vec<String> = (0..4_000).map(|at| format!("f{at}: {at}")).collect();
    let source = format!(
        "record r {{ a: int = 1 }}\nlet x = r({{{}}})\n",
        fields.join(", ")
    );
    let host = Host::new(Place::from_json(PLACE).expect("the place"), Vec::new());
    let host = host.expect("the host");
    let began = Instant::now();
    let found = check_file("a.cotl", &source, &host, &mut Disk::default());
    let took = began.elapsed();
    assert!(!found.is_empty());
    assert!(took < Duration::from_secs(5), "{took:?}");
}

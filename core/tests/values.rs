//! Values that a file computes: its functions, the functions that are given to
//! functions, the units that are counted, and what a limit does.

use std::time::{Duration, Instant};

use cotl_core::tools::load_of_any_kinds;
use cotl_core::{
    Ahead, Computed, Facts, Failure, FailureCode, Fallible, Files, Finding, Host, Loaded, Place,
    UseError, Used, Value, check_file, load,
};

struct NoFacts;

impl Facts for NoFacts {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        Err(Failure::new(
            FailureCode::NotThere,
            format!("no fact `{name}`"),
        ))
    }
}

struct NoFiles;

impl Files for NoFiles {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Err(format!("no file `{path}`").into())
    }
}

/// A place of level 3 with no pack, and with a limit of units where one is given.
fn place(units: Option<u64>) -> Host {
    let units = units.map_or(String::new(), |units| format!(", \"units\": {units}"));
    let place = format!("{{\"place\": \"run\", \"level\": 3, \"packs\": []{units}}}");
    Host::new(Place::from_json(&place).expect("the place"), Vec::new()).expect("the host")
}

/// What the `let`s of a file give, in their order.
fn computed(source: &str, units: Option<u64>) -> Vec<Computed> {
    let loaded = load("values.cotl", source, &place(units), &mut NoFiles);
    each_of(source, loaded)
}

/// The same for a file that may use values of wrong kinds, which fail.
fn computed_of_any_kinds(source: &str, units: Option<u64>) -> Vec<Computed> {
    let loaded = load_of_any_kinds("values.cotl", source, &place(units), &mut NoFiles);
    each_of(source, loaded)
}

fn each_of(source: &str, loaded: Result<Loaded, Vec<Finding>>) -> Vec<Computed> {
    let loaded = loaded.unwrap_or_else(|findings| panic!("{source}\n{findings:#?}"));
    let names: Vec<String> = loaded.lets().map(str::to_owned).collect();
    names
        .iter()
        .map(|name| {
            loaded
                .compute(name, &mut NoFacts, &Ahead(0))
                .expect("a `let` of the file")
        })
        .collect()
}

const FUNCTIONS: &str = r#"
fn short(t, n: int = 10) = (let cut = slice(t, 0, n); if len(t) > n then f"{cut}…" else t)
fn factorial(n) = if n <= 1 then 1 else n * factorial(n - 1)
fn deep(n) = if n == 0 then 0 else 1 + deep(n - 1)
fn twice(x) = [x, x]
fn raised(x, power: int, plus: int = 0) = pow(x, power) + plus
let ten = 2 * 5
"#;

/// `ops::write` writes a value as a file writes one: read as a value, what it wrote
/// gives the value again, and is written the same way.
#[test]
fn a_value_as_it_is_written_gives_the_value_again() {
    let values = [
        "none",
        "true",
        "false",
        "0",
        "-7",
        "9223372036854775807",
        "-9223372036854775807 - 1",
        "1.5",
        "1.0",
        "-0.0",
        "0.000001",
        "0.0000001",
        "100000000000000000000.0",
        "1000000000000000000000.0",
        "-123456789012345678901234567890.0",
        "0s",
        "90m",
        "1500ms",
        "-5s",
        "1.5ms",
        "2d",
        "9223372036854775.807ms",
        "-9223372036854775.808ms",
        "9007199254740993.001ms",
        r#"time.parse("2026-12-01T08:00:00Z")"#,
        r#"time.parse("2026-12-01T08:00:00.25+08:00")"#,
        r#""""#,
        r#""a \"quoted\" \\ back""#,
        r#""line\nnext\ttab""#,
        "\"two\nlines as they are written\"",
        r#""\u{1b}[31m bell \u{7} nul \u{0} del \u{7f} c1 \u{9b} cr \r""#,
        r#""{braces} $x 'single' `tick` 中文 é 😀""#,
        "[]",
        r#"[1, [2, [3.0]], "a", none]"#,
        "{}",
        r#"{a: 1, b_2: [true], "with space": none, "": 1, "中": 2, "9lives": 3, "a-b": 4}"#,
        r#"{"none": 4, "if": 5, "true": 6, "for": 7, "let": 8, "not": 9}"#,
        r#"{deep: {deeper: [{x: 1s}, "\""]}}"#,
    ];
    let written = |value: &Value| {
        let mut out = String::new();
        cotl_core::tools::ops::write(value, &mut out);
        out
    };
    for source in values {
        let first = computed(&format!("let it = {source}"), None)
            .remove(0)
            .value
            .unwrap_or_else(|failure| panic!("{source}: {failure:?}"));
        let text = written(&first);
        assert!(!text.contains(char::is_control), "{source}: {text:?}");
        let again = computed(&format!("let it = {text}"), None)
            .remove(0)
            .value
            .unwrap_or_else(|failure| panic!("{source} as {text}: {failure:?}"));
        assert_eq!(
            format!("{again:?}"),
            format!("{first:?}"),
            "{source} as {text}"
        );
        assert_eq!(written(&again), text, "{source}");
    }

    // The forms themselves.
    let rows = [
        (r#""a \"b\" \\ \u{1b}""#, r#""a \"b\" \\ \u{1b}""#),
        ("[1, 2.0, 90s, none]", "[1, 2.0, 90s, none]"),
        (r#"{a: 1, "b c": [true]}"#, r#"{a: 1, "b c": [true]}"#),
        ("0.0000001", r#"num("1e-7")"#),
        (
            r#"time.parse("2026-12-01T16:00:00+08:00")"#,
            r#"time.parse("2026-12-01T08:00:00Z")"#,
        ),
    ];
    for (source, wanted) in rows {
        let value = computed(&format!("let it = {source}"), None)
            .remove(0)
            .value
            .unwrap();
        assert_eq!(written(&value), wanted, "{source}");
    }
}

#[test]
fn a_value_gives_what_it_says() {
    // Each value, and the same value as it is written.
    let rows = [
        (r#"short("hello world, hello", 5)"#, r#""hello…""#),
        (r#"short("hi")"#, r#""hi""#),
        (r#"short("abcdef", n=3)"#, r#""abc…""#),
        ("factorial(10)", "3628800"),
        ("deep(60)", "60"),
        ("ten + ten", "20"),
        ("twice(twice(1))", "[[1, 1], [1, 1]]"),
        ("[x * 2 for x in range(5) where x % 2 == 1]", "[2, 6]"),
        ("[x for x in range(100) take 3]", "[0, 1, 2]"),
        ("[x for x in range(100) where x > 5 take 0]", "[]"),
        (r#"{(w): len(w) for w in ["b", "aa"]}"#, r#"{b: 1, aa: 2}"#),
        // A name that comes again keeps its place and gets the later value.
        (
            r#"entries({(x[0]): x[1] for x in [["a", 1], ["b", 2], ["a", 3]]})"#,
            r#"[{key: "a", value: 3}, {key: "b", value: 2}]"#,
        ),
        // `take` counts the elements, and not the fields that they leave.
        (
            r#"{(text(x % 2)): x for x in range(9) where x > 2 take 3}"#,
            r#"{"1": 5, "0": 4}"#,
        ),
        ("{(x): x for x in [\"a\"] take 0}", "{}"),
        ("{(x): x for x in []}", "{}"),
        // The name of the `for` stands in the key and in the value, and no further.
        (
            r#"(let x = "out"; [{(x): {(y): x for y in ["b"]} for x in ["a"]}, x])"#,
            r#"[{a: {b: "a"}}, "out"]"#,
        ),
        // By their names: every argument but a first one that must be given.
        (r#"replace("a-b", new="+", old="-")"#, r#""a+b""#),
        (r#"replace("a-b", "-", new="+")"#, r#""a+b""#),
        ("slice([1, 2, 3], from=1)", "[2, 3]"),
        ("range(6, step=2)", "[0, 2, 4]"),
        ("range(6, to=8)", "[6, 7]"),
        ("pow(2, power=3)", "8"),
        ("merge({a: 1, b: 1}, with={b: 2})", "{a: 1, b: 2}"),
        (r#"group(["a", "bb"], by=w => len(w))[1].key"#, "2"),
        (r#"re.replace("a1", new="b", pattern=re"\d")"#, r#""ab""#),
        (
            r#"re.replace("a1", pattern=re"\d", new=m => m.text + "!")"#,
            r#""a1!""#,
        ),
        (r#"len(re.all("a1b2", pattern=re"\d"))"#, "2"),
        (r#"path.within("/a/b", root="/a")"#, "true"),
        (
            r#"shell.flag(["ls", "-l"], short="l", long="long")"#,
            "true",
        ),
        ("raised(3, power=2)", "9"),
        // The digits of a number.
        ("text(3.42, digits=3)", r#""3.420""#),
        ("text(3, digits=3)", r#""3.000""#),
        ("text(2.5, digits=2, whole=2)", r#""02.50""#),
        ("text(7, whole=2)", r#""07""#),
        ("text(10, 16, whole=4)", r#""000a""#),
        ("text(2.5, digits=none, whole=none)", r#""2.5""#),
        (
            r#"pad("ab", 4) + "|" + pad("ab", 4, left=true)"#,
            r#""ab  |  ab""#,
        ),
        (
            r#"sort(["bb", "a", "ccc"], by=w => len(w), down=true)"#,
            r#"["ccc", "bb", "a"]"#,
        ),
        (r#"max([{n: 1}, {n: 3}], by="n").n"#, "3"),
        (r#"min(["bb", "a"], by=w => len(w))"#, r#""a""#),
        (r#"unique([1, 2, 3, 4], by=x => x % 2)"#, "[1, 2]"),
        (
            r#"group(["a", "bb", "cc"], w => len(w))"#,
            r#"[{key: 1, items: ["a"]}, {key: 2, items: ["bb", "cc"]}]"#,
        ),
        (
            r#"re.replace("a1b22", re"\d+", m => f"<{m.text}>")"#,
            r#""a<1>b<22>""#,
        ),
        (
            r#"re.replace("a1b22", re"(\d)\d?", m => m.groups[0])"#,
            r#""a1b2""#,
        ),
        // As many places as there must be.
        (r#"replace("a-b", "-", "+", exactly=1)"#, r#""a+b""#),
        (r#"replace("a-b-c", "-", "+", exactly=2)"#, r#""a+b+c""#),
        (r#"replace("abc", "-", "+", exactly=none)"#, r#""abc""#),
        (r#"replace("aaaa", "aa", "b", exactly=2)"#, r#""bb""#),
        (
            r##"re.replace("a1b22", re"\d+", "#", exactly=len([n * 2 for n in [1, 2]]))"##,
            r##""a#b#""##,
        ),
        (
            r##"re.replace("a1b22", re"\d+", "#", exactly=2)"##,
            r##""a#b#""##,
        ),
        (
            r#"re.replace("a1b22", re"\d+", m => f"<{m.text}>", exactly=len("ab"))"#,
            r#""a<1>b<22>""#,
        ),
        (
            r#"re.replace("a1", exactly=1, new=m => m.text + "!", pattern=re"\d")"#,
            r#""a1!""#,
        ),
        (
            r#"re.replace("a1b22", re"\d+", m => m.text, exactly=none)"#,
            r#""a1b22""#,
        ),
        (
            r#"[re.replace(t, re"x", m => "y", exactly=1) ?? t for t in ["x", "", "xx", "ax"]]"#,
            r#"["y", "", "xx", "ay"]"#,
        ),
        (
            r#"re.find("v1.20", re"v(\d+)\.(\d+)").groups"#,
            r#"["1", "20"]"#,
        ),
        (
            r#"[m.text for m in re.all("a1b22", re"\d+")]"#,
            r#"["1", "22"]"#,
        ),
        // The places are those of characters, whatever a character takes in bytes.
        (
            r#"re.places("é1 b22", re"\d+")"#,
            r#"[{text: "1", groups: [], from: 1, to: 2}, {text: "22", groups: [], from: 4, to: 6}]"#,
        ),
        (
            r#"re.places("日本=😀=x", re"(=)(y)?")"#,
            r#"[{text: "=", groups: ["=", none], from: 2, to: 3}, {text: "=", groups: ["=", none], from: 4, to: 5}]"#,
        ),
        // An empty match begins where it ends, and one may stand at the end of the text.
        (
            r#"[[m.from, m.to] for m in re.places("éab", re"b?")]"#,
            "[[0, 0], [1, 1], [2, 3]]",
        ),
        (
            r#"[[m.from, m.to] for m in re.places("é", re"$")]"#,
            "[[1, 1]]",
        ),
        (r#"re.places("", re"a")"#, "[]"),
        (
            r#"[[m.from, m.to] for m in re.places("", re"a*")]"#,
            "[[0, 0]]",
        ),
        (
            r#"(let t = "añ ñb ñ"; all m in re.places(t, re"ñ\w?") where slice(t, m.from, m.to) == m.text)"#,
            "true",
        ),
        (
            r#"(let t = "añ ñb ñ"; [{text: m.text, groups: m.groups} for m in re.places(t, re"(ñ)")] == re.all(t, re"(ñ)"))"#,
            "true",
        ),
        ("count x in [1, 2, 3] where x > 1", "2"),
        ("count x in [1, 2, 3]", "3"),
        ("any x in [] where x", "false"),
        ("any x in [0]", "true"),
        ("all x in [] where x", "true"),
        ("all x in [1, 0] where x", "false"),
        ("first x in [3, 4] where x > 3", "4"),
        ("first x in [3, 4]", "3"),
        (
            r#"{a: 1, "b c": 2, (upper("d")): 3}"#,
            r#"{a: 1, "b c": 2, D: 3}"#,
        ),
        ("{a: 1, a: 2}", "{a: 2}"),
        ("(let x = 2; let y = x * 3; x + y)", "8"),
        ("[1, 2][5] ?? 0", "0"),
        ("none ?? none ?? 3", "3"),
        ("{a: 1}.b ?? {a: 1}.a", "1"),
        // `??` takes what the data has not got: what is `none`, what is not there,
        // and a text that cannot be read as what was asked for.
        ("int(\"x\") ?? 0", "0"),
        ("int(\"99999999999999999999\") ?? 7", "7"),
        ("(1 + {a: none}.a) ?? 9", "9"),
        ("len({a: none}.a) ?? 3", "3"),
        ("0 or \"\" or [] or 7", "7"),
        ("1 and 2 and 0 and 3", "0"),
        ("not 0", "true"),
        ("not not not 0", "true"),
        ("-(2 + 3) * 2", "-10"),
        ("7 % 3 + 7 / 2", "4.5"),
        ("if 0 then 1 else if \"\" then 2 else 3", "3"),
        (r#""src/main.rs" matches "src/*.rs""#, "true"),
        (r#""src/main.rs" matches "*" + ".rs""#, "false"),
        (r#""src/main.rs" matches "**" + ".rs""#, "true"),
        (
            r#"f"{1 + 1} of {[1, 2, 3][-1]}: {1.5}, {true}, {90m}""#,
            r#""2 of 3: 1.5, true, 90m""#,
        ),
        ("2 not in [1, 3]", "true"),
        (r#""b" in {a: 1}"#, "false"),
        ("[1, 2, 3] ends [2, 3]", "true"),
        ("1h - 30m >= 30m", "true"),
        ("(1h + 30m) / 30m", "3.0"),
        // A num has one zero, whatever gave it.
        ("text(-(0.0))", r#""0.0""#),
        ("text(-1.0 * 0.0)", r#""0.0""#),
        ("text(0.0 / -5)", r#""0.0""#),
        ("text(-0.0 % 5)", r#""0.0""#),
        ("text(round(-0.1, 0))", r#""0.0""#),
        ("text(round(-1.0, -1))", r#""0.0""#),
        (r#"text(num("-0.0"))"#, r#""0.0""#),
        (r#"text(json.parse("-0.0"))"#, r#""0.0""#),
        (r#"json.text([-(0.0), 0.0 * -1])"#, r#""[0.0, 0.0]""#),
        (r#"f"{-(0.0)}""#, r#""0.0""#),
        // Where case does not count, a class takes what the character alone takes.
        (r#""ſ" matches re"(?i)s""#, "true"),
        (r#""ſ" matches re"(?i)[s]""#, "true"),
        (r#""S" matches re"(?i)[ſ]""#, "true"),
        (r#""ſ" matches re"(?i)[^s]""#, "false"),
        (r#""ſ" matches re"[s]""#, "false"),
    ];
    let mut source = FUNCTIONS.to_owned();
    for (at, (value, wanted)) in rows.iter().enumerate() {
        source += &format!("let value{at} = {value}\nlet wanted{at} = {wanted}\n");
    }
    let all = computed(&source, None);
    // The first `let` is that of the functions above.
    for (at, (value, wanted)) in rows.iter().enumerate() {
        let (found, said) = (&all[1 + 2 * at].value, &all[2 + 2 * at].value);
        let (Ok(found), Ok(said)) = (found, said) else {
            panic!("{value}: {found:?}, and {wanted}: {said:?}")
        };
        assert!(
            found.equals(said) && found.kind() == said.kind(),
            "{value} gives {found:?}, and not {wanted}"
        );
    }
}

#[test]
fn a_chain_is_as_long_as_a_file_lets_it_be() {
    // A chain is gone along, and not into: it stands no deeper for being longer, so
    // none of these needs more of the stack than a short one does. The value that the
    // function gives holds a record in a record, so many times.
    let long = 8_000;
    let places = ".a".repeat(long);
    let source = format!(
        r#"
fn deep(n) {{
  let r = 1
  for i in range(n) {{ set r = {{a: r}} }}
  return r
}}
fn changed(n) {{
  let r = deep(n)
  set r{places} = 7
  set r{places} += 1
  return r{places}
}}
let places = deep({long}){places}
let sums = 1{sums}
let products = 1{products}
let ands = 1{ands} and 2
let ors = 0{ors} or 3
let defaults = none{defaults} ?? 4
let failures = [][0]{failures} ?? 5
let elses = {elses}6
let lets = ({lets}a)
let set = changed({long})
let equal = deep({long}) == deep({long})
let written = len(json.text(deep({long})))
"#,
        sums = " + 1".repeat(long),
        products = " * 1".repeat(long),
        ands = " and 1".repeat(long),
        ors = " or 0".repeat(long),
        defaults = " ?? none".repeat(long),
        failures = " ?? [][0]".repeat(long),
        elses = "if 0 then 1 else ".repeat(long),
        lets = "let a = 7; ".repeat(long),
    );
    let all = computed(&source, None);
    let wanted = [
        ("places", Value::Int(1), None),
        // An operation for each `+`.
        ("sums", Value::Int(long as i64 + 1), Some(long as u64)),
        ("products", Value::Int(1), Some(long as u64)),
        ("ands", Value::Int(2), Some(long as u64 + 1)),
        ("ors", Value::Int(3), Some(long as u64 + 1)),
        ("defaults", Value::Int(4), Some(long as u64 + 1)),
        // The `??`s, and the place that is not there, each time: itself and its list.
        ("failures", Value::Int(5), Some(3 * (long as u64 + 1))),
        ("elses", Value::Int(6), Some(long as u64)),
        ("lets", Value::Int(7), Some(0)),
        ("set", Value::Int(8), None),
        ("equal", Value::bool(true), None),
        // `{"a": ` and `}` for each record, and `1`.
        ("written", Value::Int(7 * long as i64 + 1), None),
    ];
    for (at, (name, value, units)) in wanted.iter().enumerate() {
        let found = all[at]
            .value
            .as_ref()
            .unwrap_or_else(|failure| panic!("{name}: {failure:?}"));
        assert!(found.equals(value), "{name} gives {found:?}");
        if let Some(units) = units {
            assert_eq!(all[at].units, *units, "{name}");
        }
    }
}

#[test]
fn the_deepest_value_that_the_limits_allow() {
    // What computes a value by walking it calls itself for each bracket and for each
    // function between the outermost value and the innermost: at the limits, 64 of
    // the one in 64 of the other. Its stack is as deep as that, so what uses it at the
    // limits gives it a stack to match, as this test does.
    let source = format!(
        "fn f(n) = if n == 0 then 0 else {}f(n - 1){}\nlet deepest = f(62)\nlet deeper = f(63)\n",
        "-(".repeat(56),
        ")".repeat(56)
    );
    let run = move || {
        let all = computed(&source, None);
        let said = |computed: &Computed| match &computed.value {
            Ok(value) => format!("{value:?}"),
            Err(failure) => failure.code.as_str().to_owned(),
        };
        (said(&all[0]), said(&all[1]))
    };
    let thread = std::thread::Builder::new().stack_size(64 << 20).spawn(run);
    let (deepest, deeper) = thread.expect("a thread").join().expect("the values");
    assert_eq!((deepest.as_str(), deeper.as_str()), ("Int(0)", "limit"));
}

#[test]
fn a_value_that_fails_has_its_code() {
    let rows = [
        ("[1, 2][5]", "not_there"),
        ("{a: 1}.b", "not_there"),
        ("none.a", "not_there"),
        ("first x in [1] where x > 1", "not_there"),
        ("1 + \"a\"", "wrong_kind"),
        ("1 < \"a\"", "wrong_kind"),
        ("[x for x in 3]", "wrong_kind"),
        ("any x in \"abc\"", "wrong_kind"),
        ("[x for x in [1] take \"1\"]", "wrong_kind"),
        ("{(1): 2}", "wrong_kind"),
        ("{(x): x for x in [1]}", "wrong_kind"),
        ("{(x): x for x in [none]}", "not_there"),
        ("{(x): x for x in \"abc\"}", "wrong_kind"),
        ("{(x): x for x in [\"a\"] take \"1\"}", "wrong_kind"),
        ("{(x): 1 / 0 for x in [\"a\"]}", "out_of_range"),
        ("text(\"a\", digits=1)", "wrong_kind"),
        ("text(1, digits=-1)", "out_of_range"),
        (r#"replace("a-b-c", "-", "+", exactly=1)"#, "bad_input"),
        (r#"replace("abc", "-", "+", exactly=1)"#, "bad_input"),
        (r#"replace("a", "a", "b", exactly=len(""))"#, "out_of_range"),
        (
            r#"replace("a", "a", "b", exactly=len("") - 1)"#,
            "out_of_range",
        ),
        (r#"replace("a", "", "b", exactly=1)"#, "bad_input"),
        (
            r#"re.replace("a1b22", re"\d+", "x", exactly=1)"#,
            "bad_input",
        ),
        (r#"re.replace("ab", re"\d+", "x", exactly=1)"#, "bad_input"),
        (
            r#"re.replace("a1", re"\d+", "x", exactly=len(""))"#,
            "out_of_range",
        ),
        // Where there are others than so many, no value is computed for a match.
        (
            r#"re.replace("a1b22", re"\d+", m => 1 / 0, exactly=1)"#,
            "bad_input",
        ),
        (
            r#"re.replace("a1b22", re"\d+", m => 1 / 0, exactly=2)"#,
            "out_of_range",
        ),
        (
            r#"re.replace("a1", re"\d+", m => "x", exactly=len(""))"#,
            "out_of_range",
        ),
        // The kinds of all that is given are looked at before what it is.
        (
            r#"replace("a", "", "b", exactly=json.parse("\"1\""))"#,
            "wrong_kind",
        ),
        (
            r#"re.replace("a", re"b", "c", exactly=json.parse("1.0"))"#,
            "wrong_kind",
        ),
        (
            r#"re.replace("a", re"b", m => "c", exactly=json.parse("true"))"#,
            "wrong_kind",
        ),
        (
            r#"re.replace(json.parse("1"), re"b", m => "c", exactly=len(""))"#,
            "wrong_kind",
        ),
        (
            r#"re.replace(json.parse("1"), re"b", "c", exactly=len(""))"#,
            "wrong_kind",
        ),
        ("text(1, whole=0)", "out_of_range"),
        ("text(1, 16, digits=1)", "bad_arguments"),
        ("pad(\"a\", 3, lower(\"0\"))", "wrong_kind"),
        ("f\"{none}\"", "not_there"),
        ("1 + none", "not_there"),
        ("[x for x in none]", "not_there"),
        ("len({a: none}.a)", "not_there"),
        ("f\"{[1]}\"", "wrong_kind"),
        ("\"a\" matches 1", "wrong_kind"),
        ("1 matches \"a\"", "wrong_kind"),
        ("1 / 0", "out_of_range"),
        ("9223372036854775807 + 1", "out_of_range"),
        ("int(\"x\")", "bad_input"),
        // A function of the file that reaches itself stands 64 deep at most.
        ("deep(100)", "limit"),
        // And `??` takes no `limit`.
        ("deep(100) ?? 0", "limit"),
        // Nor any failure but that the data has not got what was asked for: every
        // other one is the value's own, through any number of `??`.
        ("(1 / 0) ?? 5", "out_of_range"),
        ("(\"a\" + 1) ?? \"x\"", "wrong_kind"),
        ("((1 / 0) ?? 1) ?? 2", "out_of_range"),
        ("[1, 2][\"a\"] ?? 0", "wrong_kind"),
        ("{a: 1}[0] ?? 0", "wrong_kind"),
        ("(none ?? [1, 2][\"a\"]) ?? 0", "wrong_kind"),
    ];
    let mut source = FUNCTIONS.to_owned();
    for (at, (value, _)) in rows.iter().enumerate() {
        source += &format!("let value{at} = {value}\n");
    }
    let all = computed_of_any_kinds(&source, None);
    for (at, (value, code)) in rows.iter().enumerate() {
        let failed = all[1 + at]
            .value
            .as_ref()
            .err()
            .map(|failure| failure.code.as_str());
        assert_eq!(failed, Some(*code), "{value}");
        // A wrong kind and arguments that do not go together are told when the file is
        // read, and no other failure is.
        let source = format!("{FUNCTIONS}let value = {value}\n");
        let told = check_file("values.cotl", &source, &place(None), &mut NoFiles);
        let told: Vec<_> = told.iter().map(|finding| finding.code.as_str()).collect();
        let of_a_function = value.starts_with("text(") || value.starts_with("pad(");
        let wanted: &[_] = match *code {
            // What a value is that JSON gives is not known before.
            "wrong_kind" if value.contains("json.parse") => &[],
            "wrong_kind" if of_a_function => &["bad_arguments"],
            "wrong_kind" => &["bad_kind"],
            "bad_arguments" => &["bad_arguments"],
            _ => &[],
        };
        assert_eq!(told, wanted, "{value}");
    }
}

/// The characters before a match are counted from the match before it: a text of eight times
/// as many matches takes eight times as long, and not 64 times.
#[test]
fn the_places_of_many_matches_are_counted_once() {
    let took = |many: usize| {
        let source = format!(
            "let t = \"{}\"\nlet last = [m.to for m in re.places(t, re\"a\")][-1]\n",
            "éa".repeat(many)
        );
        let begun = Instant::now();
        let last = &computed(&source, None)[1];
        let took = begun.elapsed();
        assert!(
            last.value
                .as_ref()
                .expect("a place")
                .equals(&Value::Int(2 * many as i64))
        );
        took
    };
    let least = (0..3).map(|_| took(5_000)).min().unwrap_or_default();
    let whole = (0..2).map(|_| took(40_000)).min().unwrap_or_default();
    let most = least * 20 + Duration::from_millis(50);
    assert!(whole < most, "{least:?}, {whole:?}");
}

#[test]
fn a_change_of_so_many_places_says_how_many_there_are() {
    for (value, says) in [
        (
            r#"replace("a-b-c", "-", "+", exactly=1)"#,
            "`replace`: `old` is in 2 places of the text, and `exactly` is 1",
        ),
        (
            r#"replace("a-b", "-", "+", exactly=2)"#,
            "`replace`: `old` is in 1 place of the text, and `exactly` is 2",
        ),
        (
            r#"replace("a-b", "-", "+", exactly=5000000000)"#,
            "`replace`: `old` is in 1 place of the text, and `exactly` is 5000000000",
        ),
        (
            r#"re.replace("ab", re"\d", m => m.text, exactly=1)"#,
            "`re.replace`: the pattern is nowhere in the text, and `exactly` is 1",
        ),
        (
            r#"re.replace("a1", re"\d", "", exactly=len(""))"#,
            "`re.replace`: `exactly` is 1 or more",
        ),
        (
            r#"re.replace("a1", re"\d", "", exactly=json.parse("true"))"#,
            "`re.replace` takes an int as `exactly`, and this is a bool",
        ),
    ] {
        let all = computed_of_any_kinds(&format!("let a = {value}\n"), None);
        let failure = all[0].value.as_ref().expect_err(value);
        assert_eq!(failure.message, says, "{value}");
    }
}

#[test]
fn the_units_of_a_value() {
    // One for each operation, each use of a function and each element gone through,
    // and one for each 64 bytes of a text that is gone through or made. A value that
    // is written and a name that is read count nothing.
    let rows = [
        ("7", 0),
        ("1 + 2", 1),
        ("1 + 2 * 3", 2),
        ("not not true", 2),
        ("if true then 1 else 2 + 3", 1),
        ("if false then 1 else 2 + 3", 2),
        ("\"a\" ?? (\"b\" + \"c\")", 1),
        ("0 or 1 + 1", 2),
        ("1 or 1 + 1", 1),
        // A list that is written: itself, and its elements.
        ("[1, 2, 3]", 4),
        ("{a: 1, b: 2}", 3),
        // The use of the function, and the text that it goes through.
        ("len(\"abc\")", 2),
        // The text that is made.
        ("f\"{1}{2}\"", 2),
        // The two texts that are joined, as one that is made.
        ("\"a\" + \"b\"", 2),
        // The search, the list with its elements, each element gone through, and the
        // comparison of each.
        ("count x in [1, 2, 3] where x > 1", 1 + 4 + 3 + 3),
        ("any x in [1, 2, 3] where x > 0", 1 + 4 + 1 + 1),
        // The use of a function of the file, and what it does.
        ("twice(1)", 1 + 3),
        ("ten", 1),
        ("(let x = 1 + 1; x)", 1),
        // A pattern of size 2 over one piece of text, two matches and the text made.
        (r#"re.replace("a1b22", re"\d+", "x")"#, 1 + 2 + 2 + 1),
        // With a function, the text is gone through once all the same: what is more is
        // the value of each match and the giving of it to the function.
        (r#"re.replace("a1b22", re"\d+", m => "x")"#, 6 + 2 + 2),
        (r#"re.replace("abc", re"\d+", m => "x")"#, 1 + 2 + 1),
        (r#"re.replace("abc", re"\d+", "x")"#, 1 + 2 + 1),
        // How many there must be costs nothing more.
        (r#"re.replace("a1b22", re"\d+", "x", exactly=2)"#, 6),
        (r#"replace("a-b", "-", "+")"#, 1 + 1 + 1),
        (r#"replace("a-b", "-", "+", exactly=1)"#, 3),
        (
            r#"re.replace("a1b22", re"\d+", m => "x", exactly=2)"#,
            6 + 2 + 2,
        ),
    ];
    let mut source = FUNCTIONS.to_owned();
    for (at, (value, _)) in rows.iter().enumerate() {
        source += &format!("let value{at} = {value}\n");
    }
    let all = computed(&source, None);
    for (at, (value, units)) in rows.iter().enumerate() {
        assert!(
            all[1 + at].value.is_ok(),
            "{value}: {:?}",
            all[1 + at].value
        );
        assert_eq!(all[1 + at].units, *units, "{value}");
    }
}

#[test]
fn a_host_holds_a_value_to_fewer_units_than_its_place_gives() {
    let source = "let all = [x * 2 for x in range(1000)]\nlet small = 1 + 1\n";
    let code = |computed: &Computed| {
        let failure = computed.value.as_ref().err();
        failure.map(|failure| failure.code.as_str().to_owned())
    };
    let at = |units: Option<u64>| {
        load("values.cotl", source, &place(units), &mut NoFiles).expect("it loads")
    };
    // A place that gives a value 10,000 units: the host holds this one to fewer,
    // and it ends there as it ends at the units of the place.
    let loaded = at(Some(10_000));
    let within = |name: &str, most: u64| {
        let computed = loaded.compute_within(name, most, &mut NoFacts, &Ahead(0));
        computed.expect("a `let` of the file")
    };
    let whole = loaded.compute("all", &mut NoFacts, &Ahead(0)).unwrap();
    assert!(code(&whole).is_none() && whole.units > 1000);
    let held = within("all", 50);
    assert_eq!(code(&held).as_deref(), Some("limit"));
    assert!(held.units > 50 && held.units < whole.units);
    // With what the value takes, or more, it is what it is without the hold.
    for most in [whole.units, 10_000, u64::MAX] {
        let given = within("all", most);
        assert!(
            code(&given).is_none() && given.units == whole.units,
            "{most}"
        );
    }
    assert_eq!(
        code(&within("all", whole.units - 1)).as_deref(),
        Some("limit")
    );
    assert!(code(&within("small", 50)).is_none());
    assert!(
        loaded
            .compute_within("none", 50, &mut NoFacts, &Ahead(0))
            .is_none()
    );
    // The host gives no more than the place does.
    let loaded = at(Some(50));
    let computed = loaded.compute_within("all", u64::MAX, &mut NoFacts, &Ahead(0));
    assert_eq!(code(&computed.unwrap()).as_deref(), Some("limit"));
    // A place without a limit: the value has what the host gives it.
    let loaded = at(None);
    let computed = loaded.compute_within("all", 50, &mut NoFacts, &Ahead(0));
    assert_eq!(code(&computed.unwrap()).as_deref(), Some("limit"));
}

#[test]
fn a_value_ends_at_the_units_of_its_place() {
    let source = "let all = [x * 2 for x in range(1000)]\nlet some = [x for x in range(10)] ?? []\nlet small = 1 + 1\n";
    let all = computed(source, Some(50));
    let code = |computed: &Computed| {
        computed
            .value
            .as_ref()
            .err()
            .map(|failure| failure.code.as_str().to_owned())
    };
    // The limit is met where it is passed, and `??` does not take it.
    assert_eq!(code(&all[0]).as_deref(), Some("limit"));
    assert!(all[0].units > 50 && all[0].units <= 1002);
    assert_eq!(code(&all[1]), None);
    assert_eq!(code(&all[2]), None);
    let all = computed(source, Some(15));
    assert_eq!(code(&all[1]).as_deref(), Some("limit"));
}

#[test]
fn values_made_from_the_grammar_are_of_their_kinds() {
    let files: u64 = std::env::var("COTL_STORM")
        .ok()
        .and_then(|count| count.parse().ok())
        .unwrap_or(600);
    let (mut gave, mut failed) = (0, 0);
    for seed in 0..files {
        let source = cotl_made::values::file_of(seed);
        // The reference holds each node against its kind while it computes, in a
        // build that checks itself, and stops the test where one is of another. The
        // engine computes each value first there, and is held against the reference.
        let all = std::panic::catch_unwind(|| computed_of_any_kinds(&source, Some(20_000)));
        let all = all.unwrap_or_else(|panic| {
            eprintln!("the file of the number {seed}:\n{source}");
            std::panic::resume_unwind(panic)
        });
        for computed in all {
            match computed.value {
                Ok(_) => gave += 1,
                Err(_) => failed += 1,
            }
        }
    }
    // Both happen often: a value of a kind that an operation does not take fails.
    assert!(gave * 5 > files && failed * 5 > files, "{gave} {failed}");
}

/// Functions that use one another, of which some name no type and some take nothing, in
/// whatever order they are written. What is known of one may change after another has read it.
#[test]
fn functions_in_any_order_give_values_of_their_kinds() {
    let files: u64 = std::env::var("COTL_STORM")
        .ok()
        .and_then(|count| count.parse().ok())
        .unwrap_or(10_000);
    let (mut gave, mut failed) = (0, 0);
    for seed in 0..files {
        let source = cotl_made::uses::file_of(seed);
        // As above, what is known ahead is held against each value.
        let all = std::panic::catch_unwind(|| computed_of_any_kinds(&source, Some(20_000)));
        let all = all.unwrap_or_else(|panic| {
            eprintln!("the file of the number {seed}:\n{source}");
            std::panic::resume_unwind(panic)
        });
        for computed in all {
            match computed.value {
                Ok(_) => gave += 1,
                Err(_) => failed += 1,
            }
        }
    }
    assert!(gave > files && failed * 5 > files, "{gave} {failed}");
}

/// What a function without a type in its head reads of one that takes nothing, or that names
/// the type of all that it takes, is known later than its own version has had its turn.
#[test]
fn what_is_known_of_a_function_that_takes_nothing_may_come_late() {
    let source = r#"
fn pick(c: int) = if c == 0 then 2 else f(1)
fn f(n) = g()
fn g() = h(1)
fn h(x) = k(x)
fn k(y) = y == 1
fn half(x) = x / 2
fn scaled(x) = half(x)
fn base(u: int) = if u == 0 then 1 else scaled(1)
fn total(n) = base(1) + n
let r0 = pick(1)
let r1 = total(1)
"#;
    let all = computed(source, None);
    let values: Vec<Value> = all.into_iter().filter_map(|it| it.value.ok()).collect();
    assert!(values[0].equals(&Value::bool(true)), "{:?}", values[0]);
    assert!(
        values[1].equals(&Value::num(1.5).expect("a number")),
        "{:?}",
        values[1]
    );
}

/// A file whose functions name no type, and use one another and a value of theirs.
const OPEN: &str = r#"
let base = twice(4)
fn twice(n) = n + n
fn above(n, by = base) = twice(n) + by
fn turns(k, x) = if k <= 0 then x else turns(k - 1, x == 1)
fn all(n, of) {
  let sum = 0
  for i in range(n) {
    if i == of { return sum }
    set sum = above(sum, i)
  }
  return sum
}
"#;

#[test]
fn a_function_of_another_file_is_used_with_values_of_every_kind() {
    struct Folder;
    impl Files for Folder {
        fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
            Ok(Used {
                name: path.to_owned(),
                text: OPEN.to_owned(),
            })
        }
    }
    let source = r#"
use "open.cotl" as open
let ints = open.above(1)
let given = open.above(1, 2)
let texts = open.twice("ab")
let nums = open.above(0.5)
let mixed = open.above(1, 0.5)
let bools = open.twice(true)
let turned = [open.turns(k, 1) for k in range(4)]
let turned_bool = open.turns(1, false)
let whole = open.all(5, none)
let until = open.all(5, 3)
let part = open.all(5, 2.0)
let widest = open.twice(9223372036854775807)
"#;
    // The engine and the reference compute each beside one another, in a build that checks
    // itself.
    let loaded = load_of_any_kinds("values.cotl", source, &place(None), &mut Folder);
    let found: Vec<String> = each_of(source, loaded)
        .into_iter()
        .map(|computed| match computed.value {
            Ok(value) => {
                let mut out = String::new();
                cotl_core::tools::ops::write(&value, &mut out);
                out
            }
            Err(failure) => failure.code.as_str().to_owned(),
        })
        .collect();
    assert_eq!(
        found,
        [
            "10",
            "4",
            "\"abab\"",
            "9.0",
            "2.5",
            "wrong_kind",
            "[1, true, false, false]",
            "false",
            "26",
            "4",
            "1",
            "out_of_range",
        ]
    );
}

#[test]
fn a_default_that_is_computed_is_held_to_its_type() {
    let source = r#"
let word = "x"
fn sized(n: int = len(word)) = n + 1
fn typed(n: int = word) = n
fn flag(on: bool = len(word)) = on
fn or_none(n: int = none) = n ?? 0
let a = sized()
let b = typed(2)
let c = typed()
let d = flag()
let e = flag(true)
let f = or_none()
"#;
    let codes: Vec<String> = computed_of_any_kinds(source, None)
        .into_iter()
        .map(|computed| match computed.value {
            Ok(_) => "ok".to_owned(),
            Err(failure) => failure.code.as_str().to_owned(),
        })
        .collect();
    assert_eq!(
        codes,
        [
            "ok",
            "ok",
            "ok",
            "bad_arguments",
            "bad_arguments",
            "ok",
            "ok"
        ]
    );
}

/// `ops::write_most` writes a value up to so many bytes, and `…` for what is left: the
/// cut is between two characters, and a value that fits is written as `ops::write`
/// writes it.
#[test]
fn a_value_is_written_up_to_so_many_bytes() {
    let mut record = cotl_core::Record::default();
    record.set(
        "né".into(),
        Value::list(vec![Value::text("aé"), Value::Int(12)]),
    );
    let value = Value::list(vec![Value::Record(record), Value::None]);
    let mut whole = String::new();
    cotl_core::tools::ops::write(&value, &mut whole);
    assert_eq!(whole, "[{\"né\": [\"aé\", 12]}, none]");
    for most in 0..whole.len() + 3 {
        let mut out = String::from("x = ");
        let fits = cotl_core::tools::ops::write_most(&value, &mut out, most);
        assert_eq!(fits, most >= whole.len(), "{most}");
        if fits {
            assert_eq!(out, format!("x = {whole}"));
        } else {
            // The longest beginning of the value that is whole characters.
            let mut cut = most;
            while !whole.is_char_boundary(cut) {
                cut -= 1;
            }
            assert_eq!(out, format!("x = {}…", &whole[..cut]), "{most}");
        }
    }
}

/// A pattern is matched in one pass over the text, so it has no group that looks
/// ahead or behind and no place that asks for what a group took before. The reader
/// tells each with a way to write it, and what it shows is cotl: it is read at a
/// place, and on these texts it gives what is written beside them. That is what
/// Python's matcher finds there with the pattern of the first column, which was run
/// once and written down; this test does not run it.
#[test]
fn the_way_to_write_what_a_pattern_has_not_is_cotl() {
    let rows = [
        (r"\w+(?==)", "key=value", r#""key""#),
        (r"\b(?!tmp)\w+", "atmp tmp1 b", r#"["atmp", "b"]"#),
        (r"(?<==)\w+", "key=value", r#""value""#),
        (r"(?<!=)\w+", "=ab c", r#""b""#),
        (r"(?<!=)\w+", "ab", r#""ab""#),
        (r"^(\w+)=\1$", "ab=ab", "true"),
        (r"^(\w+)=\1$", "ab=ac", "false"),
        (r"^(\w+)=\1$", "ab", "false"),
        (r"^(?P<w>\w+)=(?P=w)$", "ab=ab", "true"),
        (r"^(?<w>\w+)=\k<w>$", "ab=ac", "false"),
    ];
    for (pattern, text, gives) in rows {
        let source = format!("let found = re.all(\"\", re'{pattern}')\n");
        let findings = cotl_core::check(&source, &place(None));
        assert_eq!(findings.len(), 1, "{pattern}: {findings:#?}");
        let hint = findings[0]
            .hint
            .as_deref()
            .unwrap_or_else(|| panic!("{pattern}: no hint"));
        let (_, shown) = hint.split_once(": ").expect("a way, and what shows it");
        assert_eq!(
            written(&format!("let t = \"{text}\"\nlet found = {shown}\n")),
            gives,
            "{pattern}: {shown}"
        );
    }
    // The other ways that the hints name, each beside the pattern that it stands for.
    let others = [
        // `^(?=.*\d)[a-z0-9]{4,}$`: a test of its own.
        (
            r#""abc1" matches re"^[a-z0-9]{4,}$" and "abc1" matches re"\d""#,
            "true",
        ),
        (
            r#""abcd" matches re"^[a-z0-9]{4,}$" and "abcd" matches re"\d""#,
            "false",
        ),
        // `q(?!u)`: a group that may be missing.
        (
            r#"[m.text for m in re.all("quit qat q", re"q(u)?") where m.groups[0] == none]"#,
            r#"["q", "q"]"#,
        ),
    ];
    for (value, gives) in others {
        assert_eq!(
            written(&format!("let t = \"\"\nlet found = {value}\n")),
            gives,
            "{value}"
        );
    }
}

/// What the second `let` of a file gives, as a file writes it.
fn written(source: &str) -> String {
    let found = &computed(source, None)[1];
    let mut written = String::new();
    cotl_core::tools::ops::write(found.value.as_ref().expect("a value"), &mut written);
    written
}

#[test]
fn the_brace_that_closes_a_value_is_found_as_in_a_text_with_values() {
    use cotl_core::tools::closing_brace;
    for (text, at) in [
        ("front.folder} and more", Some(12)),
        ("} at once", Some(0)),
        // A record inside the value has braces of its own.
        ("{a: 1}.a} rest }", Some(8)),
        // A brace in a text is none, in either kind of quotes, in a pattern and in
        // a text with values, whose own values have braces too.
        (r#""}" + '}' + f"{x}}}"} rest"#, Some(20)),
        (r#"s matches re"a{2}"} x"#, Some(18)),
        // Nothing closes these: no brace, a comment that takes the rest of the
        // line, a text without its end, and a brace that a record took.
        ("front.folder", None),
        ("front.folder # }", None),
        (r#""} no end"#, None),
        ("{a: 1", None),
        ("", None),
    ] {
        assert_eq!(closing_brace(text), at, "{text:?}");
    }
    // The text is read up to the brace: what follows may be anything.
    let long = format!("x}}{}", "\"{".repeat(100_000));
    assert_eq!(closing_brace(&long), Some(1));
}

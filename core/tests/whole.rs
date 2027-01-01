//! Uses of the actions of a file that never wait: a step uses one as a function is used, and
//! what it asks, gives, fails with and counts is what its steps say, one after another. Each
//! run is done by the engine with the reference beside it, which does every step alone, and
//! the two are held against each other.

use cotl_core::{
    Ahead, Facts, Fallible, Files, Host, Loaded, Needs, Pack, Place, Record, Reply, UseError, Used,
    Value, load,
};

const DESK: &str = r#"{"pack": "desk", "facts": [{"name": "ticks"}], "actions": [
    {"name": "echo", "main": "value", "gives": {}, "params": {"type": "object", "properties": {"value": {}}, "required": ["value"]}}
]}"#;

/// What every action of these tests may use.
const HEAD: &str = r#"
record size { wide: int, high: int = 1 }
fn two() = 2
fn bad() = json.parse("[]")[0]
fn deep(n) = if n == 0 then 0 else deep(n - 1) + 1
action area(of: size) { return of.wide * of.high }
action all(sizes: [size], from: int = 0) {
  let sum = from
  for one in sizes { area one as each_one; set sum += each_one }
  return sum
}
action times(n: int, by: int = two()) { return n * by }
action broken(n: int, by: int = bad()) { return n * by }
action same_of(x: list) { return x }
action grown(x: list) { let y = x; set y += [4]; set y += [5]; return y }
action small(n: int) {
  if n > 2 { fail "too large" }
  return "small"
}
action down(n: int) {
  if n == 0 { return 0 }
  down n - 1 as below
  return below + 1
}
action even(n: int) { if n == 0 { return true }; odd n - 1 as other; return other }
action odd(n: int) { if n == 0 { return false }; even n - 1 as other; return other }
action to_function(n: int, more: int) {
  if n == 0 { return deep(more) }
  to_function n - 1 more=more as below
  return below
}
action first_of(xs: list) {
  for x in xs { while true { if x > 1 { return x }; break } }
}
action nothing() { let a = 1 }
"#;

struct NoFiles;

impl Files for NoFiles {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Err(format!("no file `{path}`").into())
    }
}

/// One other file, `lib.cotl`, which has the actions of [`HEAD`].
struct Lib;

impl Files for Lib {
    fn used(&mut self, _: &str, _: &str) -> Result<Used, UseError> {
        Ok(Used {
            name: "lib.cotl".to_owned(),
            text: HEAD.to_owned(),
        })
    }
}

struct Ticks;

impl Facts for Ticks {
    fn fact(&mut self, _: &str, _: &[Value]) -> Fallible<Value> {
        Ok(Value::Int(3))
    }
}

fn loaded(source: &str, limits: &str) -> Loaded {
    let place = format!(r#"{{"place": "run", "level": 3, "packs": ["desk"]{limits}}}"#);
    let packs = vec![Pack::from_json(DESK).expect("the pack")];
    let host = Host::new(Place::from_json(&place).expect("the place"), packs).expect("the host");
    let read = if source.starts_with("use ") {
        load("whole.cotl", source, &host, &mut Lib)
    } else {
        load("whole.cotl", source, &host, &mut NoFiles)
    };
    read.unwrap_or_else(|findings| panic!("{source}\n{findings:#?}"))
}

/// What a run of `main` asked of its host, how it ended and where, and what it counted.
#[derive(Debug, PartialEq)]
struct Ran {
    asked: Vec<String>,
    how: String,
    units: u64,
}

fn text_of(value: &Value) -> String {
    let mut out = String::new();
    cotl_core::tools::ops::write(value, &mut out);
    out
}

/// A run of `main`, by the engine with the reference beside it: each thing that the one
/// needs, the end with its place, and what is counted at each of them are held against what
/// the other has.
fn ran(loaded: &Loaded) -> Ran {
    let mut run = loaded
        .start_checked("main", Record::default())
        .expect("`main`");
    let mut asked = Vec::new();
    let mut needs = run.go(None, &mut Ticks, &Ahead(0));
    let how = loop {
        let (id, reply) = match needs {
            Needs::Call { id, args, .. } => {
                let value = args.get_str("value").cloned().unwrap_or(Value::None);
                asked.push(text_of(&value));
                (id, Reply::Gave(value))
            }
            Needs::Wait { id, .. } => {
                asked.push("wait".to_owned());
                (id, Reply::Go)
            }
            Needs::Done(value) => break format!("done {}", text_of(&value)),
            Needs::Failed(failure) => {
                let at = failure
                    .at
                    .as_ref()
                    .map_or(String::new(), |at| format!(" at {}:{}", at.file, at.line));
                break format!("{failure}{at}");
            }
            other => panic!("the run needs {other:?}"),
        };
        needs = run.go(Some((id, reply)), &mut Ticks, &Ahead(0));
    };
    Ran {
        asked,
        how,
        units: run.units(),
    }
}

/// The uses, with what `main` asks and how it ends.
const USES: &[(&str, &[&str], &str)] = &[
    // What is given and what comes back, of each kind of place.
    (
        "times 3 as a; times 3 by=5 as b; echo [a, b]",
        &["[6, 15]"],
        "done none",
    ),
    (
        "area {wide: 3, high: 4, note: \"x\"} as a; echo a",
        &["12"],
        "done none",
    ),
    (
        "all [{wide: 3, high: 2}, {wide: 5}] from=ticks as a; echo a; return a",
        &["14"],
        "done 14",
    ),
    ("nothing as a; echo a; nothing", &["none"], "done none"),
    (
        "first_of [1, 0, 7, 9] as a; first_of [] as b; echo [a, b]",
        &["[7, none]"],
        "done none",
    ),
    (
        "small 1 as a; if a == \"small\" { small 2 as b; echo b }",
        &["\"small\""],
        "done none",
    ),
    // A list that the use was given, one that it gives, and one that nothing takes.
    (
        "let a = [1]; same_of a as b; set b += [2]; set a += [3]; echo [a, b]",
        &["[[1, 3], [1, 2]]"],
        "done none",
    ),
    (
        "let a = [n for n in range(200)]; same_of a; set a += [1]; grown a; set a += [1]; return len(a)",
        &[],
        "done 202",
    ),
    (
        "let all_of = []; for n in range(4) { grown [n] as b; set b += [n]; set all_of += [b] }; return all_of",
        &[],
        "done [[0, 4, 5, 0], [1, 4, 5, 1], [2, 4, 5, 2], [3, 4, 5, 3]]",
    ),
    // Uses inside one another, up to the depth of the place and past it. A function that an
    // action uses stands below the actions.
    (
        "down 6 as a; even 5 as b; echo [a, b]",
        &["[6, false]"],
        "done none",
    ),
    (
        "down 7 as a; return a",
        &[],
        "limit: actions of the file stand more than 8 deep inside one another at whole.cotl:22",
    ),
    (
        "even 9 as a; return a",
        &[],
        "limit: actions of the file stand more than 8 deep inside one another at whole.cotl:25",
    ),
    ("to_function 2 more=3 as a; return a", &[], "done 3"),
    (
        "to_function 2 more=5 as a; return a",
        &[],
        "limit: functions of the file stand more than 8 deep inside one another at whole.cotl:28",
    ),
    // What fails: in the steps of the use, in what it is given and in what it is not given.
    (
        "echo 1; small 3 as a; echo a",
        &["1"],
        "failed: too large at whole.cotl:17",
    ),
    (
        "broken 1 as a; return a",
        &[],
        "not_there: the list has 0 elements, and none at 0 at whole.cotl:36",
    ),
    ("broken 1 by=3 as a; return a", &[], "done 3"),
    (
        "let x = json.parse(\"[true]\"); times (x[0]) as a; return a",
        &[],
        "bad_arguments: `n` of `times` takes an int, and this is a bool at whole.cotl:36",
    ),
    (
        "let x = json.parse(\"[{}]\"); all x as a; return a",
        &[],
        "bad_arguments",
    ),
    // The same actions used in ways that wait: their steps are done one at a time.
    (
        "small 3 as a else { echo failed.message }; small 1 as b; echo b",
        &["\"too large\"", "\"small\""],
        "done none",
    ),
    (
        "small 3 retry 2 else pass; down 2 retry 1 as a; echo a",
        &["2"],
        "done none",
    ),
    (
        "times n each n in range(3) as a; times 9 as b; echo [a, b]",
        &["[[0, 2, 4], 18]"],
        "done none",
    ),
    // Actions that end the run, wait or need the host, themselves or through others.
    ("quits 1; echo 2", &["1"], "done none"),
    ("halts 2; echo 1; halts 1; echo 2", &["1"], "done none"),
    ("through 1; echo 2", &["1"], "done none"),
    ("waits 2 as a; echo a", &["wait", "2"], "done none"),
    (
        "asks 2 as a; asks a as b; echo b",
        &["2", "2", "2"],
        "done none",
    ),
    (
        "for n in range(3) { asks n as a; if a == 1 { echo \"one\" } }",
        &["0", "1", "\"one\"", "2"],
        "done none",
    ),
];

/// Actions that are not done as a whole.
const WAITING: &str = "
action quits(n: int) { if n == 1 { echo n; stop } }
action halts(n: int) { if n == 1 { stop } }
action through(n: int) { quits n; echo 3 }
action waits(n: int) { wait 1s; return n }
action asks(n: int) { echo n as a; return a }
";

#[test]
fn a_use_of_an_action_that_never_waits() {
    for (steps, asked, how) in USES {
        let source = format!("{HEAD}action main() {{ {steps} }}\n{WAITING}");
        let depth = r#", "limits": {"depth": 8}"#;
        let free = ran(&loaded(&source, depth));
        assert_eq!(free.asked, *asked, "{steps}");
        assert!(free.how.starts_with(how), "{steps}\n{}", free.how);
        // At every limit of units the engine and the reference end alike, at one place.
        for units in 1..=free.units {
            let limits = format!(r#", "units": {units}{depth}"#);
            let held = ran(&loaded(&source, &limits));
            if units == free.units {
                assert_eq!(held, free, "{steps}, {units} units");
            } else if !asked.contains(&"wait") {
                // The units of a run begin anew after a wait.
                assert!(
                    held.how.starts_with("limit: "),
                    "{steps}, {units}: {}",
                    held.how
                );
            }
        }
    }
}

#[test]
fn a_use_of_an_action_of_another_file() {
    let source = "use \"lib.cotl\" as lib
action main() {
  let sum = 0
  for n in range(5) { lib.times n as a; lib.all [{wide: n}] from=a as b; set sum += b }
  lib.broken sum
}
";
    let free = ran(&loaded(source, ""));
    assert_eq!(
        free.how,
        "not_there: the list has 0 elements, and none at 0 at whole.cotl:5"
    );
    for units in 1..free.units {
        let held = ran(&loaded(source, &format!(r#", "units": {units}"#)));
        assert!(held.how.starts_with("limit: "), "{units}: {}", held.how);
    }
}

/// The instructions that begin a use, in what a file is made into.
fn uses_in(source: &str) -> usize {
    let rows = loaded(source, "").rows();
    let called = rows.lines().filter(|line| line.contains("  Call "));
    called.count()
}

#[test]
fn which_uses_are_done_as_a_whole() {
    let main = "action main() { let n = 0; for x in [1, 2] { f x as y; set n += y }; return n }\n";
    let with = |f: &str| uses_in(&format!("{main}{f}"));
    // In the steps of `main`.
    assert_eq!(with("action f(n: int) { return n }"), 1);
    // In those, and in what the use itself is made into beside its steps.
    let nested = "action f(n: int) { g n as y; return y }\n";
    assert_eq!(with(&format!("{nested}action g(n: int) {{ return n }}")), 3);
    let itself = "action f(n: int) { if n == 0 { return 0 }; f n - 1 as y; return y }";
    assert_eq!(with(itself), 3);
    // Not where a step waits, needs the host or ends the run, there or further down.
    for step in [
        "wait 1s",
        "echo n",
        "stop",
        "defer { echo n }",
        "defer { let left = n; set left += 1 }",
        "wait until n == 1 up to 1s",
        "f n else pass",
        "f n retry 1",
        "f m each m in [1]",
    ] {
        assert_eq!(
            with(&format!(
                "action f(n: int) {{ if n == 9 {{ {step} }}; return n }}"
            )),
            0
        );
        let further = format!("{nested}action g(n: int) {{ if n == 9 {{ {step} }}; return n }}")
            .replace("f n else", "g n else")
            .replace("f n retry", "g n retry")
            .replace("f m each", "g m each");
        assert_eq!(with(&further), 0, "{step}");
    }
    let deeper = |step: &str| {
        let g = "action g(n: int) { h n as y; return y }";
        with(&format!(
            "{nested}{g}\naction h(n: int) {{ {step}; return n }}"
        ))
    };
    assert_eq!((deeper("let a = 1"), deeper("wait 1s")), (5, 0));
    // The first action of a file says nothing of the first of the file that it uses.
    let beside = |step: &str| {
        uses_in(&format!(
            "use \"lib.cotl\" as lib
action first() {{ {step} }}
action main() {{ lib.area {{wide: 2}} as a; return a }}
"
        ))
    };
    assert!(beside("wait 1s") > 0);
    assert_eq!(beside("wait 1s"), beside("let a = 1"));
}

/// The uses at which a row stops for its host, in what the steps of `main` are made into.
fn stops_in(source: &str) -> usize {
    let rows = loaded(source, "").rows();
    // The mark of a use, which stands where the others say a kept value.
    let asks = |line: &&str| line.contains("  Kept ") && line.contains(" k2147483646 ");
    rows.lines().filter(asks).count()
}

/// A loop in which nothing is awaited but plain uses of the actions of a pack has a row that
/// stops at each of them.
#[test]
fn which_loops_stop_for_their_host() {
    let of = |steps: &str| {
        stops_in(&format!(
            "action main(n: int) {{ {steps} }}\naction own(n: int) {{ echo n }}\n"
        ))
    };
    for (stops, steps) in [
        (1, "for x in [1, 2] { echo x }"),
        (1, "for x in range(n) where x != 1 take 2 { echo x }"),
        (1, "while n > 1 { echo n }"),
        (2, "for x in [1, 2] { echo x as y; echo y }"),
        (
            2,
            "for x in [1, 2] { if x == n { echo x } else { echo n } }",
        ),
        // Loops in one another have one row together, which is that of the outermost.
        (
            1,
            "for x in [1, 2] { for y in [x] { while y < n { echo y } } }",
        ),
        (2, "for x in [1, 2] { for y in [x] { echo y }; echo x }"),
        // That one is no more in one where something else in it is awaited.
        (1, "for x in [1, 2] { for y in [x] { echo y }; wait 1s }"),
        (1, "if n == 1 { for x in [1, 2] { echo x } }"),
        (1, "defer { for x in [1, 2] { echo x } }; let a = 1"),
        // Not where there is no loop, and not where no host is asked.
        (0, "echo n; echo n"),
        (0, "for x in [1, 2] { let a = x }"),
        // Nor where a step in it waits for anything else.
        (0, "for x in [1, 2] { echo x; wait 1s }"),
        (0, "for x in [1, 2] { echo x else pass }"),
        (0, "for x in [1, 2] { echo x else { let a = 1 } }"),
        (0, "for x in [1, 2] { echo x retry 1 }"),
        (0, "for x in [1, 2] { echo y each y in [x] }"),
        (0, "for x in [1, 2] { echo x; own x }"),
        (0, "for x in [1, 2] { defer { let a = x }; echo x }"),
        (0, "for x in [1, 2] { echo x; wait until x == n up to 1s }"),
    ] {
        assert_eq!(of(steps), stops, "{steps}");
    }
}

#[test]
fn a_version_uses_the_versions_of_others() {
    // Both for values of any kind, and both once more for an int. In those of an int nothing
    // is done with a value that may be of any kind.
    let source = "fn one(a) = a + 1
fn two(a) = one(a) + 1
action main() { return two(1) }
";
    let rows = loaded(source, "").rows();
    let ops = rows.lines().filter(|line| !line.starts_with("unit"));
    let ops = ops.filter_map(|line| line.split_whitespace().nth(1));
    let count = |op: &str| ops.clone().filter(|found| *found == op).count();
    assert_eq!((count("Add"), count("IntAddI")), (2, 2), "{rows}");
    assert_eq!((count("Move"), count("IntMove")), (1, 1), "{rows}");
}

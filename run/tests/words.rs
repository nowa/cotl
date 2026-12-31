//! The command line of RFC 0018 as a test: each row of its table gives the arguments,
//! or the usage, that the table says, and the usage of its quick start is the one that
//! is printed.

use cotl_core::{ActionHead, Files, Record, UseError, Used, Value, load};
use cotl_run::words::{Words, arguments, listing, usage};

const RFC_0018: &str =
    include_str!("../../docs/en/rfcs/0018-cotl-run-a-host-for-everyday-scripts.md");

struct NoFiles;

impl Files for NoFiles {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Err(format!("no file `{path}`").into())
    }
}

/// The heads of the actions of a script, as the host has them after it read the file.
fn heads(source: &str) -> Vec<ActionHead> {
    let loaded = load("script.cotl", source, &cotl_run::host(), &mut NoFiles)
        .unwrap_or_else(|found| panic!("{found:#?}\n{source}"));
    loaded.heads().cloned().collect()
}

fn head(written: &str) -> ActionHead {
    heads(&format!("{written} {{ }}\n")).remove(0)
}

/// A value as the table writes it.
fn written(value: &Value) -> String {
    match value {
        Value::Text(text) => format!("\"{}\"", text.as_str()),
        Value::Int(int) => int.to_string(),
        Value::Bool(_) => value.holds().to_string(),
        Value::List(list) => {
            let elements: Vec<String> = list.iter().map(written).collect();
            format!("[{}]", elements.join(", "))
        }
        other => panic!("the table has no {other:?}"),
    }
}

/// The arguments as the table writes them: `source="a.txt" jobs=8`, in the order of
/// the head.
fn shown(head: &ActionHead, arguments: &Record) -> String {
    let given: Vec<String> = head
        .params
        .iter()
        .filter_map(|param| {
            let value = arguments.get_str(&param.name)?;
            Some(format!("{}={}", param.name, written(value)))
        })
        .collect();
    given.join(" ")
}

fn words(line: &str) -> Vec<String> {
    line.split_whitespace().map(str::to_owned).collect()
}

/// What the words give, as the table says it.
fn outcome(head: &ActionHead, line: &str) -> String {
    match arguments(head, &words(line)) {
        Words::Arguments(arguments) => shown(head, &arguments),
        Words::Help => "The usage, status 0".to_owned(),
        Words::Wrong(_) => "The usage, status 2".to_owned(),
    }
}

#[test]
fn every_row_of_the_command_line_gives_what_the_table_says() {
    let start = RFC_0018
        .find("The command line, for the head `")
        .expect("the table of the command line");
    let section = &RFC_0018[start..];
    let written = section.split('`').nth(1).expect("the head in code ticks");
    assert_eq!(
        written,
        "action main(source, dest = \"out\", jobs: int = 4, force: bool = false, tag: list = [])"
    );
    let head = head(written);
    let rows = section
        .lines()
        .skip_while(|line| !line.starts_with("| Words |"))
        .skip(2);
    let mut read = 0;
    for row in rows.take_while(|line| line.starts_with('|')) {
        let (given, says) = row[2..row.len() - 2]
            .split_once(" | ")
            .expect("the two cells of a row");
        let given = if given == "No word" {
            ""
        } else {
            given.trim_matches('`')
        };
        let says = says
            .strip_prefix('`')
            .map_or(says, |says| says.trim_end_matches('`'));
        assert_eq!(outcome(&head, given), says, "{row}");
        read += 1;
    }
    // The number is written down, so that a row that is passed over is seen.
    assert_eq!(read, 22);

    // The line below the table, for a head whose names are one letter each.
    let letters = self::head("action main(f: bool = true, n: int = 1)");
    assert!(section.contains(
        "the words `--no-f -n=5` give `f=false n=5`, and `-n5` is the usage with status 2"
    ));
    assert_eq!(outcome(&letters, "--no-f -n=5"), "f=false n=5");
    assert_eq!(outcome(&letters, "-n5"), "The usage, status 2");
}

/// The second table: entries that hand words on, each row with the entry that it is of.
#[test]
fn every_row_of_the_entries_that_hand_words_on_gives_what_the_table_says() {
    let start = RFC_0018
        .find("Two entries that hand words on, `")
        .expect("the table of the entries that hand words on");
    let section = &RFC_0018[start..];
    let mut written = section.split('`').skip(1).step_by(2);
    let heads: Vec<ActionHead> = [written.next(), written.next()]
        .into_iter()
        .map(|written| head(written.expect("a head in code ticks")))
        .collect();
    let rows = section
        .lines()
        .skip_while(|line| !line.starts_with("| Entry |"))
        .skip(2);
    let mut read = 0;
    for row in rows.take_while(|line| line.starts_with('|')) {
        let cells: Vec<&str> = row[2..row.len() - 2].split(" | ").collect();
        let [entry, given, says] = cells.as_slice() else {
            panic!("a row of three cells: {row}");
        };
        let entry = entry.trim_matches('`');
        let head = heads.iter().find(|head| head.name == entry).expect(row);
        let given = if *given == "No word" {
            ""
        } else {
            given.trim_matches('`')
        };
        // A parameter that got no word has the value after its `=`, which is `[]`.
        let says = match says.trim_matches('`') {
            "args=[]" => "",
            says => says,
        };
        assert_eq!(outcome(head, given), says, "{row}");
        read += 1;
    }
    assert_eq!(read, 13);
}

/// Before the parameters in front of it have their values, a word is an option or the
/// word of one of them, and behind that every word is an element as it is.
#[test]
fn the_words_that_are_left_are_taken_as_they_are() {
    let at = |head: &str, line: &str| outcome(&self::head(head), line);
    let two = "action main(host, port: int, command: words)";
    for (line, says) in [
        ("a 1 x", "host=\"a\" port=1 command=[\"x\"]"),
        (
            "--port 1 a -v --port 2 -- --help",
            "host=\"a\" port=1 command=[\"-v\", \"--port\", \"2\", \"--\", \"--help\"]",
        ),
        ("--port=1 --host=a x", "host=\"a\" port=1 command=[\"x\"]"),
        ("a -- 1 -- x", "host=\"a\" port=1 command=[\"--\", \"x\"]"),
        ("--host -- 1 --", "host=\"--\" port=1 command=[\"--\"]"),
        ("a -1 -2", "host=\"a\" port=-1 command=[\"-2\"]"),
        ("a --help 1 x", "The usage, status 0"),
        ("a x 1", "The usage, status 2"),
        ("a 1", "The usage, status 2"),
        ("a --speed 1 x", "The usage, status 2"),
        ("--host a --host b 1 x", "The usage, status 2"),
    ] {
        assert_eq!(at(two, line), says, "{line}");
    }
    // A default of its own, and what the usage says.
    let some = head("action main(args: words = [\"--all\"])");
    assert_eq!(outcome(&some, ""), "");
    assert_eq!(outcome(&some, "-x"), "args=[\"-x\"]");
    assert_eq!(
        usage("x.cotl", None, &some),
        "usage: x.cotl [ARGS …]\n  ARGS …  words, [\"--all\"] without it\n"
    );
    assert!(usage("x.cotl", None, &head(two)).starts_with("usage: x.cotl HOST PORT COMMAND …\n"));
    // What a person reads who started it with too little, or with a `list`.
    assert_eq!(
        why(&head(two), "a 1"),
        "`command` takes one word at the least: with `command: words = []` in the head it takes none as well"
    );
    assert_eq!(
        why(&head(two), "a --command x"),
        "`--command` names no parameter"
    );
    assert_eq!(
        why(&head("action main(args: list = [])"), "a --lib"),
        "`--lib` names no parameter: a `list` takes no word that begins with `-`, and `args: words` in the head takes every word that is left"
    );
}

/// An entry of which nothing says whose a word is starts by no command line, and the
/// checker says so of the entries of a file and of nothing else.
#[test]
fn a_head_that_no_command_line_can_start_is_told() {
    let told = |source: &str| -> Vec<String> {
        let found = cotl_core::check(source, &cotl_run::host());
        let told = found.iter().map(|finding| {
            assert!(!finding.is_error(), "{finding:?}");
            let (line, column) = (finding.start.line, finding.start.column);
            format!("{line}:{column} {} {}", finding.code, finding.message)
        });
        told.collect()
    };
    for (head, name, why) in [
        (
            "args: words, dest",
            "14",
            "`args` of type `words` takes every word that is left, and none comes to `dest`",
        ),
        (
            "args: words, more: words",
            "14",
            "`args` of type `words` takes every word that is left, and none comes to `more`",
        ),
        (
            "v: bool = false, args: words",
            "1",
            "nothing says whether a word is for `v`, which is a `bool`, or for `args` of type `words`",
        ),
        (
            "v: bool, args: words",
            "1",
            "nothing says whether a word is for `v`, which is a `bool`, or for `args` of type `words`",
        ),
        (
            "host, tags: list, args: words",
            "7",
            "nothing says whether a word is for `tags`, which is a `list`, or for `args` of type `words`",
        ),
        (
            "host, as_who = none, args: words = []",
            "7",
            "nothing says whether a word is for `as_who`, which may be left out, or for `args` of type `words`",
        ),
        (
            "host, key: bytes",
            "7",
            "`key` is of type `bytes`, and a word may be meant as digits, as base64 or as a path",
        ),
        (
            "host, keys: [bytes] = []",
            "7",
            "`keys` is of type `[bytes]`, and a word may be meant as digits, as base64 or as a path",
        ),
        (
            "host, on_or_off: [bool]",
            "7",
            "`on_or_off` is of type `[bool]`, and no word is a `bool`",
        ),
        (
            "host, rows: [list]",
            "7",
            "`rows` is of type `[list]`, and no word is a list",
        ),
        (
            "host, rows: [words]",
            "7",
            "`rows` is of type `[words]`, and no word is a list",
        ),
        (
            "host, rows: [[int]]",
            "7",
            "`rows` is of type `[[int]]`, and no word is a list",
        ),
        (
            "host, ports: [int], args: words",
            "7",
            "nothing says whether a word is for `ports`, which is a `[int]`, or for `args` of type `words`",
        ),
    ] {
        let column = "action test(".len() + name.parse::<usize>().unwrap();
        assert_eq!(
            told(&format!("action test({head}) {{ }}\n")),
            [format!(
                "1:{column} unfit_head no command line can start `test`: {why}"
            )],
            "{head}"
        );
        assert_eq!(
            self::why(&self::head(&format!("action test({head})")), "a b"),
            why
        );
        // No entry: the file's own, one beside `main`, and a function.
        assert_eq!(told(&format!("action _test({head}) {{ }}\n")), [""; 0]);
        assert_eq!(
            told(&format!("action test({head}) {{ }}\naction main() {{ }}\n")),
            [""; 0]
        );
        assert_eq!(told(&format!("fn test({head}) = 1\n")), [""; 0]);
    }
    assert_eq!(
        told("action test(args: words) { }\naction on(host, port: int, args: words = []) { }\n"),
        [""; 0]
    );
    // A host that starts nothing from a command line has no such rule.
    let rules = cotl_run::host_of_rules(None, None, true).expect("the place `serve`");
    assert_eq!(
        cotl_core::check("action test(args: words, dest) { }\n", &rules),
        []
    );
}

/// Why words do not fit, in the line that stands before the usage.
fn why(head: &ActionHead, line: &str) -> String {
    match arguments(head, &words(line)) {
        Words::Wrong(why) => why,
        other => panic!("{line}: {other:?}"),
    }
}

/// A `[TYPE]` takes the words that a `list` does, each read as a word of its type.
#[test]
fn a_list_of_a_type_takes_a_word_for_each_element() {
    let of = |line: &str| {
        let head = head(
            "action main(name, ports: [int] = [], kinds: [\"a\" | \"b\"] = [], t: [text] = [])",
        );
        match arguments(&head, &words(line)) {
            Words::Arguments(args) => shown(&head, &args),
            Words::Wrong(why) => why,
            Words::Help => "help".to_owned(),
        }
    };
    for (line, wanted) in [
        ("x", "name=\"x\""),
        ("x 80 -1", "name=\"x\" ports=[80, -1]"),
        (
            "x 1e3 2.0 -0.0 9007199254740993.0",
            "name=\"x\" ports=[1000, 2, 0, 9007199254740993]",
        ),
        (
            "x --ports 80 --ports=81 --kinds b y z",
            "name=\"x\" ports=[80, 81] kinds=[\"b\"] t=[\"y\", \"z\"]",
        ),
        ("x -t 1 -t 2", "name=\"x\" t=[\"1\", \"2\"]"),
        ("x 80 y", "`y` is no int, for `ports`"),
        ("x --kinds c", "`c` is none of \"a\" | \"b\", for `kinds`"),
        ("x --ports", "`--ports` needs a value"),
        (
            "x -v",
            "`-v` names no parameter: a `[text]` takes no word that begins with `-`, and `t: words` in the head takes every word that is left",
        ),
    ] {
        assert_eq!(of(line), wanted, "{line}");
    }
    let head = head("action main(ports: [int], days: [time] = [])");
    let usage = usage("s.cotl", None, &head);
    assert!(
        usage.starts_with("usage: s.cotl PORTS … [DAYS …]\n"),
        "{usage}"
    );
}

#[test]
fn what_does_not_fit_is_told_in_one_line() {
    let head = head(
        "action main(source, dest = \"out\", jobs: int = 4, force: bool = false, tag: list = [], \
         mode: \"fast\" | \"slow\" = \"fast\", n: num = 1.5, with: record = {}, v: bool = false)",
    );
    assert_eq!(why(&head, ""), "`source` is not given");
    assert_eq!(why(&head, "a --jobs many"), "`many` is no int, for `jobs`");
    assert_eq!(why(&head, "a --speed 3"), "`--speed` names no parameter");
    assert_eq!(why(&head, "a --jobs"), "`--jobs` needs a value");
    assert_eq!(why(&head, "a --jobs 2 --jobs 3"), "`jobs` is given twice");
    assert_eq!(why(&head, "a --force --no-force"), "`force` is given twice");
    assert_eq!(why(&head, "a --force=true"), "`--force` takes no value");
    assert_eq!(why(&head, "a --no-dest"), "`--no-dest` names no parameter");
    assert_eq!(
        why(&head, "a --mode quick"),
        "`quick` is none of \"fast\" | \"slow\", for `mode`"
    );
    assert_eq!(
        why(&head, "a --n x"),
        "`--n` names no parameter: the option of `n` is -n"
    );
    assert_eq!(
        why(&head, "a -dest b"),
        "`-dest` names no parameter: the option of `dest` is --dest"
    );
    assert_eq!(why(&head, "a -vv"), "`-vv` names no parameter");
    assert_eq!(
        why(&head, "a --with [1]"),
        "`[1]` is no record written as JSON, for `with`"
    );
    assert_eq!(why(&head, "a -n 1e999"), "`1e999` is no num, for `n`");
    // A number is not cut for an `int`, and not rounded to one that it holds.
    for word in [
        "1.9",
        "-0.5",
        "4503599627370496.5",
        "9223372036854775808",
        "1e-1",
    ] {
        let line = format!("a --jobs {word}");
        assert_eq!(why(&head, &line), format!("`{word}` is no int, for `jobs`"));
    }
    // A list that its option filled takes no further word.
    assert_eq!(
        why(&head, "a b 1 --tag x fast 2.5 {} more"),
        "no parameter is left for `more`"
    );
    // A word stays on the line that tells of it, whatever it holds.
    let odd = [
        "a".to_owned(),
        "--jobs".to_owned(),
        "1\n2\u{1b}[31m".to_owned(),
    ];
    let Words::Wrong(told) = arguments(&head, &odd) else {
        panic!("no usage");
    };
    assert_eq!(told, "`1\\n2\\u{1b}[31m` is no int, for `jobs`");
    // The first that is read decides.
    assert_eq!(
        why(&head, "a --speed 3 --help"),
        "`--speed` names no parameter"
    );
    assert!(matches!(
        arguments(&head, &words("a --help --speed 3")),
        Words::Help
    ));
    assert!(matches!(
        arguments(&head, &words("a b c d e f g h i --help")),
        Words::Help
    ));
}

#[test]
fn every_type_of_a_parameter_is_read_from_its_word() {
    let head = head(
        "action main(source, jobs: int = 4, n: num = 1.5, mode: \"fast\" | \"slow\" = \"fast\", \
         with: record = {}, out_dir = \".\", v: bool = false, rest: list = [])",
    );
    let Words::Arguments(given) = arguments(
        &head,
        &words("a -3 -0.5 slow {\"k\":[1,2]} - -v x -- --y -z"),
    ) else {
        panic!("no arguments");
    };
    assert!(matches!(given.get_str("jobs"), Some(Value::Int(-3))));
    assert!(matches!(given.get_str("n"), Some(Value::Num(n)) if n.get() == -0.5));
    assert!(matches!(given.get_str("mode"), Some(Value::Text(text)) if text.as_str() == "slow"));
    assert!(matches!(given.get_str("with"), Some(Value::Record(record)) if record.len() == 1));
    assert!(matches!(given.get_str("out_dir"), Some(Value::Text(text)) if text.as_str() == "-"));
    assert!(given.get_str("v").is_some_and(Value::holds));
    assert_eq!(
        written(given.get_str("rest").unwrap()),
        "[\"x\", \"--y\", \"-z\"]"
    );

    // A `_` of a name is a `-` of its option, and a value may follow `=`.
    let Words::Arguments(given) =
        arguments(&head, &words("a --out-dir=/tmp --no-v --rest=1 --rest 2"))
    else {
        panic!("no arguments");
    };
    assert!(matches!(given.get_str("out_dir"), Some(Value::Text(text)) if text.as_str() == "/tmp"));
    assert!(given.get_str("v").is_some_and(|v| !v.holds()));
    assert_eq!(written(given.get_str("rest").unwrap()), "[\"1\", \"2\"]");
    assert_eq!(given.len(), 4);

    // A parameter named `help` takes the option, and one named `no_v` takes `--no-v`.
    let head = self::head("action main(help: bool = false, v: bool = false, no_v = \"\")");
    let Words::Arguments(given) = arguments(&head, &words("--help --no-v x")) else {
        panic!("no arguments");
    };
    assert!(given.get_str("help").is_some_and(Value::holds));
    assert!(matches!(given.get_str("no_v"), Some(Value::Text(text)) if text.as_str() == "x"));
    assert!(given.get_str("v").is_none());
}

#[test]
fn the_usage_of_the_quick_start_is_the_one_that_is_printed() {
    let start = RFC_0018
        .find("### A script is an action")
        .expect("the first script");
    let script = RFC_0018[start..]
        .split("```text\n")
        .nth(1)
        .and_then(|rest| rest.split("```").next())
        .expect("the script in its block");
    let deploy = heads(script).remove(0);
    let printed = usage("deploy.cotl", None, &deploy);
    assert_eq!(
        printed,
        "usage: deploy.cotl SERVER [--dry]\n  \
         Builds the site and puts it on a server.\n  \
         SERVER  text\n  \
         --dry   bool, false without it\n"
    );
    // The same lines stand in the quick start, after the line that starts the script.
    let quick = RFC_0018.find("$ ./deploy.cotl\n").expect("the quick start");
    assert!(RFC_0018[quick..].starts_with(&format!("$ ./deploy.cotl\n{printed}$ echo $?\n2\n")));
}

#[test]
fn a_usage_says_how_each_parameter_is_taken() {
    let head = head(
        "# Makes copies.\n# Each of them is smaller.\n\
         action copy(source, dest = \"out\", jobs: int = 4, force: bool = false, quiet: bool = true, \
         y: bool, mode: \"fast\" | \"slow\" = \"fast\", out_dir = path.join([\"a\", \"b\"]), tag: list = [])",
    );
    assert_eq!(
        usage("tasks.cotl", Some("copy"), &head),
        "usage: tasks.cotl copy SOURCE [DEST] [JOBS] [--force] [--no-quiet] -y|--no-y [MODE] [OUT_DIR] [TAG …]
  Makes copies.
  Each of them is smaller.
  SOURCE      text
  DEST        text, \"out\" without it
  JOBS        int, 4 without it
  --force     bool, false without it
  --no-quiet  bool, true without it
  -y|--no-y   bool
  MODE        \"fast\" | \"slow\", \"fast\" without it
  OUT_DIR     text, path.join([\"a\", \"b\"]) without it
  TAG …       list, [] without it
"
    );
    assert_eq!(
        usage("x.cotl", None, &self::head("action main()")),
        "usage: x.cotl\n"
    );
}

#[test]
fn a_script_without_main_lists_its_actions() {
    let start = RFC_0018
        .find("A justfile written again.")
        .expect("the justfile");
    let script = RFC_0018[start..]
        .split("```text\n")
        .nth(1)
        .and_then(|rest| rest.split("```").next())
        .expect("the script in its block");
    let heads = heads(script);
    assert_eq!(
        listing("tasks.cotl", heads.iter()),
        "usage: tasks.cotl ACTION [WORD …]
  check  Formats, lints and tests: what a change must pass.
  test   Runs the tests whose names hold the filter.
  clean  Removes what the build made.
"
    );
}

/// A duration is a number with its unit, as a file writes it, and a time a text of RFC
/// 3339. A `-` before a duration makes no option of it.
#[test]
fn a_duration_and_a_time_are_read_from_their_words() {
    let head = head("action main(by: duration, at: time = none)");
    let read = |line: &str| match arguments(&head, &words(line)) {
        Words::Arguments(given) => {
            let by = match given.get_str("by") {
                Some(Value::Duration(by)) => by.0,
                other => panic!("{line}: {other:?}"),
            };
            let at = match given.get_str("at") {
                Some(Value::Time(_)) => "a time",
                None => "nothing",
                other => panic!("{line}: {other:?}"),
            };
            format!("{by} {at}")
        }
        _ => "wrong".to_owned(),
    };
    for (line, wanted) in [
        ("90s", "90000000 nothing"),
        ("1.5h", "5400000000 nothing"),
        ("-5s", "-5000000 nothing"),
        ("--by -5s", "-5000000 nothing"),
        ("--by=250ms", "250000 nothing"),
        ("1d 2026-12-24T09:00:00Z", "86400000000 a time"),
        ("5m --at=2026-12-24T09:00:00+08:00", "300000000 a time"),
        // A number alone says no unit, and nothing else of the language is read.
        ("90", "wrong"),
        ("5s+5s", "wrong"),
        ("s", "wrong"),
        ("-", "wrong"),
        ("5m tomorrow", "wrong"),
        ("5m 2026-12-24", "wrong"),
    ] {
        assert_eq!(read(line), wanted, "{line}");
    }
    assert!(why(&head, "90").contains("is no duration, as `90s` or `1.5h`, for `by`"));
    // A word of a shell may hold a space, and what a file may have beside a value is
    // no part of a duration.
    for word in ["5s ", " 5s", "5s # soon", "- 5s"] {
        let read = arguments(&head, &[word.to_owned()]);
        assert!(!matches!(read, Words::Arguments(_)), "{word:?}");
    }
    let usage = usage("x.cotl", None, &head);
    assert!(usage.contains("  BY  duration\n"), "{usage}");
    assert!(usage.contains("  AT  time, none without it\n"), "{usage}");
}

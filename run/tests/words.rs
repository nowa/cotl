//! The command line of RFC 0018 as a test: each row of its table gives the arguments,
//! or the usage, that the table says, and the usage of its quick start is the one that
//! is printed.

use cotl_core::{ActionHead, Files, Record, Used, Value, load};
use cotl_run::words::{Words, arguments, listing, usage};

const RFC_0018: &str =
    include_str!("../../docs/en/rfcs/0018-cotl-run-a-host-for-everyday-scripts.md");

struct NoFiles;

impl Files for NoFiles {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, String> {
        Err(format!("no file `{path}`"))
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

/// Why words do not fit, in the line that stands before the usage.
fn why(head: &ActionHead, line: &str) -> String {
    match arguments(head, &words(line)) {
        Words::Wrong(why) => why,
        other => panic!("{line}: {other:?}"),
    }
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

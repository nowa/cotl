//! The guide, `cotl guide`, held against the tool that carries it: each example of a
//! page is a file that `cotl check` accepts, each piece of code in a table is accepted
//! in one of the shapes that a piece may have, and each list of a page has the names
//! that the tool has. So a page cannot say what this version does not take.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

mod common;

use common::Starts;

const TOPICS: [&str; 4] = ["language", "run", "serve", "moving"];
const RFC_0017: &str = include_str!("../../docs/en/rfcs/0017-a-language-for-rules-and-steps.md");
const RFC_0018: &str =
    include_str!("../../docs/en/rfcs/0018-cotl-run-a-host-for-everyday-scripts.md");

fn cotl_in(folder: &Path, arguments: &[&str]) -> Output {
    // Nothing of the environment of the one who runs the tests reaches the tool, so
    // nothing of it can stand in what a test prints.
    Command::new(env!("CARGO_BIN_EXE_cotl"))
        .env_clear()
        .args(arguments)
        .current_dir(folder)
        .ended()
}

fn cotl(arguments: &[&str]) -> Output {
    cotl_in(&common::temp_dir(), arguments)
}

fn out(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("the output is UTF-8")
}

fn err(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("the errors are UTF-8")
}

fn page(topic: &str) -> String {
    let printed = cotl(&["guide", topic]);
    assert!(printed.status.success(), "{topic}: {}", err(&printed));
    out(&printed)
}

/// A folder of one test, which is removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path = common::temp_dir().join(format!("cotl-guide-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&path).expect("the folder is made");
        Self(path)
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.0.join(name), text).expect("the file is written");
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A fenced block of a page: the words after its fence, its text, and the line of the
/// page on which the text begins.
struct Block {
    words: Vec<String>,
    text: String,
    line: usize,
}

impl Block {
    fn is(&self, kind: &str) -> bool {
        self.words.first().is_some_and(|word| word == kind)
    }

    /// What a word `NAME=VALUE` after the fence says, and an empty text for a word
    /// `NAME` alone.
    fn option(&self, name: &str) -> Option<&str> {
        self.words
            .iter()
            .skip(1)
            .find_map(|word| match word.split_once('=') {
                Some((key, value)) if key == name => Some(value),
                None if word == name => Some(""),
                _ => None,
            })
    }
}

fn blocks(page: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut open: Option<Block> = None;
    for (number, line) in page.lines().enumerate() {
        match (&mut open, line.strip_prefix("```")) {
            (None, Some(words)) => {
                open = Some(Block {
                    words: words.split_whitespace().map(str::to_owned).collect(),
                    text: String::new(),
                    line: number + 2,
                });
            }
            (Some(_), Some("")) => blocks.extend(open.take()),
            (Some(block), _) => {
                block.text.push_str(line);
                block.text.push('\n');
            }
            (None, None) => {}
        }
    }
    assert!(open.is_none(), "a block of the page is not closed");
    blocks
}

/// Writes the blocks of a page into a folder: a block fenced as `cotl` under the name
/// of its `file=`, or under a name of its number, and a pack under the name of its
/// `pack=`. Gives the files of cotl, each with its block.
fn written<'a>(scratch: &Scratch, blocks: &'a [Block]) -> Vec<(String, &'a Block)> {
    let mut files = Vec::new();
    // What `cotl-http-server --pack` writes.
    let served = include_str!("../../http-server/pack.json");
    scratch.write("http_server.json", served);
    for (number, block) in blocks.iter().enumerate() {
        if block.is("json") {
            if let Some(pack) = block.option("pack") {
                scratch.write(&format!("{pack}.json"), &block.text);
            }
        } else if block.is("cotl") {
            let name = match block.option("file") {
                Some(name) => name.to_owned(),
                None => format!("block{number}.cotl"),
            };
            scratch.write(&name, &block.text);
            files.push((name, block));
        }
    }
    files
}

#[test]
fn guide_prints_one_page_or_all_of_them() {
    let all = cotl(&["guide"]);
    assert!(all.status.success());
    let all = out(&all);
    let mut from = 0;
    for topic in TOPICS {
        let one = page(topic);
        assert!(one.starts_with("# "), "{topic} begins with its title");
        assert!(
            one.ends_with('\n') && !one.ends_with("\n\n"),
            "{topic} ends with one line end"
        );
        // All of them is each of them, in this order, with an empty line between two.
        let at = all[from..].find(one.trim_end()).map(|at| at + from);
        assert!(
            at.is_some(),
            "{topic} stands in the whole guide, after the page before it"
        );
        from = at.expect("found") + one.trim_end().len();
    }
    assert_eq!(&all[from..], "\n");

    let unknown = cotl(&["guide", "rules"]);
    assert_eq!(unknown.status.code(), Some(2));
    assert_eq!(
        err(&unknown),
        "cotl guide: no topic is named `rules`\n    the topics: language, run, serve, moving\n"
    );
    assert_eq!(out(&unknown), "");
    assert_eq!(cotl(&["guide", "run", "serve"]).status.code(), Some(2));
    // The usage names the command.
    assert!(err(&cotl(&[])).contains("cotl guide [language | run | serve | moving]"));
}

#[test]
fn each_example_of_the_guide_is_a_file_that_check_accepts() {
    let mut checked = 0;
    for topic in TOPICS {
        let page = page(topic);
        let blocks = blocks(&page);
        let scratch = Scratch::new(&format!("examples-{topic}"));
        for (name, block) in written(&scratch, &blocks) {
            // With no option: a file that is no script says its place in its first
            // line. No error, and no warning either: a page shows nothing that the
            // checker would have a person write otherwise.
            let done = cotl_in(&scratch.0, &["check", &name]);
            assert_eq!(
                (out(&done).as_str(), err(&done).as_str()),
                ("ok: 1 file\n", ""),
                "the block of `cotl guide {topic}` at line {}",
                block.line
            );
            // And it is in the layout of `cotl fmt`: a page shows the language as the
            // tool writes it.
            let laid_out = cotl_in(&scratch.0, &["fmt", "--check", &name]);
            assert_eq!(
                (out(&laid_out).as_str(), err(&laid_out).as_str()),
                ("ok: 1 file\n", ""),
                "the block of `cotl guide {topic}` at line {}",
                block.line
            );
            checked += 1;
        }
    }
    assert!(checked >= 20, "{checked} blocks were checked");
}

/// The names that a piece of a table may use, given by a wrapper around it, and two
/// actions and a file to use.
const BEFORE: &str = r#"action _row(a = "", b = "", t = "", n0: int = 0, k = "", v = "", d0: record = {}, xs0: list = [],
            files: list = [], urls: list = [], cmd: list = [], vars: record = {}, dir = "",
            log = "", tmp = "", url = "", p: record = {}, done: record = {}) {
  let n = n0
  let d = d0
  let xs = xs0
  let rest = cmd
"#;
const AFTER: &str = "
}
action _work(x) { return x }
action _fetch(u) { return u }
";

/// The shapes that a piece of code in a table may have, each as the file in which the
/// piece is checked.
fn shapes(piece: &str) -> Vec<(&'static str, String)> {
    let inside = |steps: String| format!("use \"lib.cotl\" as lib\n{BEFORE}  {steps}{AFTER}");
    vec![
        (
            "an item of a file",
            format!("{piece}\n{BEFORE}  out.print lib.root(){AFTER}"),
        ),
        (
            "an action, which is a file of its own",
            format!("{piece}\n"),
        ),
        (
            "a parameter of an action",
            format!("action main({piece}) {{ }}\n"),
        ),
        ("steps", inside(piece.to_owned())),
        ("a value", inside(format!("let _v = {piece}"))),
        (
            "the parts of a call",
            inside(format!("proc.run cmd {piece}")),
        ),
        (
            "the parts of a start",
            inside(format!("proc.start cmd {piece}")),
        ),
        ("a stream", inside(format!("for _x in {piece} {{ }}"))),
        (
            "a value in an else",
            inside(format!("proc.run cmd else {{ let _v = {piece} }}")),
        ),
    ]
}

/// The pieces of code in the column `Here` of each table of a page, each with the
/// line of the page that it stands on.
fn pieces(page: &str) -> Vec<(usize, String)> {
    let mut pieces = Vec::new();
    // The column that is headed `Here`, in the table that is open.
    let mut column: Option<Option<usize>> = None;
    for (number, line) in page.lines().enumerate() {
        if !line.starts_with('|') {
            column = None;
            continue;
        }
        let line = line.replace("\\|", "\u{0}");
        let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
        let Some(here) = column else {
            column = Some(cells.iter().position(|cell| *cell == "Here"));
            continue;
        };
        let Some(here) = here else { continue };
        if cells[0].chars().all(|c| "-: ".contains(c)) {
            continue;
        }
        for (count, part) in cells[here].split('`').enumerate() {
            if count % 2 == 1 {
                pieces.push((number + 1, part.replace('\u{0}', "|")));
            }
        }
    }
    pieces
}

#[test]
fn each_piece_of_code_in_a_table_is_accepted_in_a_shape() {
    // A piece that is only a word of the language, as a row may name one.
    const WORDS: [&str; 8] = [
        "fn",
        "action",
        "main",
        "retry",
        "wait until",
        "fail",
        "let",
        "words",
    ];
    let scratch = Scratch::new("pieces");
    scratch.write("lib.cotl", "fn root() = \".\"\n");
    let mut checked = 0;
    for topic in TOPICS {
        for (line, piece) in pieces(&page(topic)) {
            // A command line of the tool is no text of the language.
            if piece.starts_with("cotl ") || WORDS.contains(&piece.as_str()) {
                continue;
            }
            checked += 1;
            let mut said = Vec::new();
            let accepted = shapes(&piece).into_iter().any(|(shape, text)| {
                scratch.write("piece.cotl", &text);
                let done = cotl_in(&scratch.0, &["check", "piece.cotl"]);
                let first = out(&done).lines().next().unwrap_or_default().to_owned();
                said.push(format!("as {shape}: {first}"));
                done.status.success()
            });
            assert!(
                accepted,
                "`{piece}` at line {line} of `cotl guide {topic}` is accepted in no shape:\n{}",
                said.join("\n")
            );
        }
    }
    assert!(checked >= 100, "{checked} pieces were checked");
}

/// What stands between the quotes after `"name": ` in each line of JSON.
fn names(lines: &str) -> Vec<String> {
    lines
        .lines()
        .filter_map(|line| line.split_once("\"name\": \""))
        .filter_map(|(_, rest)| rest.split_once('"'))
        .map(|(name, _)| name.to_owned())
        .collect()
}

/// The pieces of code of a text, each as it stands between two backticks.
fn code(text: &str) -> Vec<&str> {
    text.split('`').skip(1).step_by(2).collect()
}

/// What stands in a text after some words, up to the words that end it.
fn between<'a>(text: &'a str, after: &str, until: &str) -> &'a str {
    let rest = text
        .split(after)
        .nth(1)
        .unwrap_or_else(|| panic!("no `{after}` in the text"));
    rest.split(until).next().expect("a text has a first part")
}

#[test]
fn the_page_of_the_language_names_its_words_and_its_functions() {
    let page = page("language");
    // The words that are never names: the list of the page is that of RFC 0017.
    let never = code(between(RFC_0017, "**Words that are never names:**", "."));
    assert_eq!(never.len(), 20, "{never:?}");
    assert_eq!(
        code(between(&page, "These words are never names", ".")),
        never
    );
    // The words that begin a step, and so name no action in one.
    let step = code(between(
        RFC_0017,
        "At the start of a step, ",
        " are the language's",
    ));
    assert_eq!(step.len(), 9, "{step:?}");
    assert_eq!(
        code(between(
            &page,
            "At the start of a step, ",
            " are the language's"
        )),
        step
    );
    // Each function of the language, by its name before a bracket.
    let functions = names(&out(&cotl(&["describe", "--json", "function"])));
    assert!(functions.len() >= 50, "{} functions", functions.len());
    for function in &functions {
        assert!(
            page.contains(&format!("{function}(")),
            "`{function}` is on the page"
        );
    }
    // The site has a page of the language of its own, in two languages.
    for language in ["en", "zh"] {
        let at = format!(
            "{}/../docs/{language}/guide/language.md",
            env!("CARGO_MANIFEST_DIR")
        );
        let page = std::fs::read_to_string(&at).expect("the page of the site");
        let list: Vec<&str> = page
            .split("```")
            .find_map(|block| block.strip_prefix("text\nlen(x)"))
            .expect("the list of the functions")
            .split_whitespace()
            .filter_map(|word| Some(word.split_once('(')?.0))
            .collect();
        for function in functions.iter().filter(|function| **function != "len") {
            assert!(
                list.contains(&function.as_str()),
                "`{function}` is not in {at}"
            );
        }
    }
    // The codes with which a value fails.
    for code in [
        "not_there",
        "bad_input",
        "wrong_kind",
        "out_of_range",
        "refused",
        "limit",
    ] {
        assert!(
            page.contains(&format!("\n{code} ")),
            "`{code}` is in the list of the codes"
        );
    }
}

#[test]
fn the_page_of_a_host_has_each_name_as_the_tool_writes_it() {
    // The head of each fact and each action of `cotl run`, as `cotl describe place`
    // prints it, begins a line of the page: so a parameter that is added or taken away
    // is one that the page has or has no more.
    let run = page("run");
    let described = out(&cotl(&["describe", "place", "run"]));
    let heads: Vec<&str> = described
        .lines()
        .filter(|line| line.starts_with("fact ") || line.starts_with("action "))
        .collect();
    assert!(heads.len() >= 30, "{} names", heads.len());
    for head in heads {
        assert!(
            run.lines()
                .any(|line| line == head || line.starts_with(&format!("{head} "))),
            "the page of `run` has no line that begins with `{head}`"
        );
    }
    // The failures of the host's actions, as RFC 0018 lists them, but for the one of
    // `--parallel processes`.
    for code in [
        "exit",
        "signal",
        "late",
        "no_program",
        "not_text",
        "no_file",
        "io",
    ] {
        assert!(
            run.contains(&format!("\n{code} ")),
            "`{code}` is in the list of the codes"
        );
    }

    // The page of `serve` names each event of the place, and each option of the host.
    let serve = page("serve");
    let events = names(
        &out(&cotl(&["describe", "--json", "place", "serve"]))
            .lines()
            .filter(|line| line.starts_with("{\"kind\": \"event\""))
            .collect::<Vec<_>>()
            .join("\n"),
    );
    assert_eq!(events, ["clock.at", "clock.tick", "file.changed"]);
    for event in events {
        assert!(
            serve.contains(&format!("on {event} ")),
            "a rule on `{event}` is on the page"
        );
    }
    for option in [
        "--lines NAME",
        "--pack FILE",
        "--state FOLDER",
        "--place FILE",
        "--trace",
        "--json",
        "--dry-run",
    ] {
        assert!(
            serve.contains(&format!("\n{option} ")),
            "`{option}` is in the list of the options"
        );
    }

    // What `cotl run` has and this place has not is said on the page, each by its
    // name: a rule that uses one of them is an error here.
    let of = |place: &str| -> Vec<String> {
        names(
            &out(&cotl(&["describe", "--json", "place", place]))
                .lines()
                .filter(|line| !line.starts_with("{\"kind\": \"place\""))
                .collect::<Vec<_>>()
                .join("\n"),
        )
    };
    let here = of("serve");
    let lacking: Vec<String> = of("run")
        .into_iter()
        .filter(|name| !here.contains(name))
        .collect();
    assert!(!lacking.is_empty(), "the two places differ");
    for name in lacking {
        assert!(
            serve.contains(&format!("`{name}`")),
            "the page of `serve` does not say that `{name}` is not here"
        );
    }
}

#[test]
fn the_page_of_moving_has_each_row_that_the_host_promises() {
    // RFC 0018 says of `moving` that it has at least the rows of two tables. Each piece
    // of code in the first column of such a row is in a table of the page.
    let page = page("moving");
    let tables = between(RFC_0018, "- **`moving`** has at least these", "\n### ");
    let mut rows = 0;
    for line in tables.lines().filter(|line| line.starts_with('|')) {
        // The head of a table and the line under it are no rows.
        if line.starts_with("| In ") || line.starts_with("|-") {
            continue;
        }
        rows += 1;
        let first = line.replace("\\|", "\u{0}");
        let first = first
            .trim_matches('|')
            .split('|')
            .next()
            .expect("a row has a first cell");
        for piece in code(first) {
            let piece = piece.replace('\u{0}', "\\|");
            assert!(
                page.lines()
                    .any(|line| line.starts_with('|') && line.contains(&format!("`{piece}`"))),
                "no row of the page has `{piece}`"
            );
        }
    }
    assert!(rows >= 30, "{rows} rows of RFC 0018");
}

#[test]
fn what_a_page_shows_of_the_tool_is_what_the_tool_prints() {
    // The usage of the first script of the page of `run`.
    let run = page("run");
    let scratch = Scratch::new("shown-run");
    written(&scratch, &blocks(&run));
    let usage = cotl_in(&scratch.0, &["run", "greet.cotl", "--help"]);
    assert!(usage.status.success(), "{}", err(&usage));
    assert!(
        run.contains(&out(&usage)),
        "the page has the usage:\n{}",
        out(&usage)
    );
    let greeted = cotl_in(
        &scratch.0,
        &["run", "greet.cotl", "ann", "bob", "--times", "2", "--loud"],
    );
    assert_eq!(
        out(&greeted),
        "HELLO, ANN\nHELLO, ANN\nHELLO, BOB\nHELLO, BOB\n"
    );

    // The rule of the page of `serve`, worked out with the event that the page gives.
    let serve = page("serve");
    let scratch = Scratch::new("shown-serve");
    written(&scratch, &blocks(&serve));
    let tried = cotl_in(
        &scratch.0,
        &[
            "try",
            "hooks.cotl:10",
            "--assume",
            "env=\"t\"",
            "--event",
            r#"{"headers": {"x-hook-token": "t"}, "json": {"ref": "refs/heads/main"}}"#,
        ],
    );
    assert!(tried.status.success(), "{}", err(&tried));
    assert!(
        serve.contains(&out(&tried)),
        "the page has what `cotl try` prints:\n{}",
        out(&tried)
    );
    assert!(serve.contains("cotl try hooks.cotl:10 --assume env='\"t\"'"));
}

/// The page of the folder of the language, in its two languages.
const READMES: [(&str, &str); 2] = [
    ("README.md", include_str!("../../README.md")),
    ("README.zh.md", include_str!("../../README.zh.md")),
];

#[test]
fn the_page_of_the_folder_shows_what_the_tool_takes_and_prints() {
    let mut shown: Vec<Vec<(Vec<String>, String)>> = Vec::new();
    for (name, page) in READMES {
        let blocks = blocks(page);
        let scratch = Scratch::new(&format!("folder-{name}"));
        let mut checked = 0;
        for (file, block) in written(&scratch, &blocks) {
            let done = cotl_in(&scratch.0, &["check", &file]);
            assert_eq!(
                (out(&done).as_str(), err(&done).as_str()),
                ("ok: 1 file\n", ""),
                "the block of {name} at line {}",
                block.line
            );
            checked += 1;
        }
        assert_eq!(checked, 2, "{name} has a script and a rule");

        // What the page shows of the tool, under the line of each command.
        let usage = cotl_in(&scratch.0, &["run", "release.cotl", "--help"]);
        assert!(usage.status.success(), "{}", err(&usage));
        let effects = cotl_in(&scratch.0, &["effects", "release.cotl"]);
        assert!(effects.status.success(), "{}", err(&effects));
        let dry = cotl_in(
            &scratch.0,
            &[
                "run",
                "--dry-run",
                "--assume",
                "proc.read=\" M a.md\"",
                "release.cotl",
                "/srv/site",
            ],
        );
        assert_eq!(dry.status.code(), Some(1), "{}", err(&dry));
        for (command, printed) in [
            ("cotl run release.cotl --help", out(&usage)),
            ("cotl effects release.cotl", out(&effects)),
            (
                "cotl run --dry-run --assume proc.read='\" M a.md\"' release.cotl /srv/site",
                out(&dry) + &err(&dry),
            ),
        ] {
            assert!(
                page.contains(&format!("$ {command}\n{printed}```")),
                "{name} has what `{command}` prints:\n{printed}"
            );
        }

        shown.push(
            blocks
                .iter()
                .map(|block| (block.words.clone(), block.text.clone()))
                .collect(),
        );
    }
    // The two languages show the same files and the same of the tool.
    assert_eq!(shown[0], shown[1]);
}

/// Starts the tool in a folder with these variables, and with nothing else of the
/// environment of the one who runs the tests.
fn cotl_with(folder: &Path, variables: &[(&str, &str)], arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cotl"))
        .env_clear()
        .envs(variables.iter().copied())
        .args(arguments)
        .current_dir(folder)
        .ended()
}

#[test]
fn the_session_that_the_page_of_serve_shows_is_what_the_host_says() {
    use std::os::unix::fs::PermissionsExt;
    let serve = page("serve");
    let blocks = blocks(&serve);
    let scratch = Scratch::new("session");
    written(&scratch, &blocks);
    // The rules of the page are used as they stand. The programs that they start are
    // two of this test, which do nothing: the host finds them in the one folder of
    // its path.
    let bin = scratch.0.join("bin");
    std::fs::create_dir(&bin).expect("the folder is made");
    for program in ["git", "systemctl"] {
        let path = bin.join(program);
        std::fs::write(&path, "#!/bin/sh\nexit 0\n").expect("the program is written");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .expect("the program may be started");
    }
    let shown = |begins: &str| -> &str {
        blocks
            .iter()
            .find(|block| block.is("text") && block.text.starts_with(begins))
            .map(|block| block.text.as_str())
            .unwrap_or_else(|| panic!("no block of the page begins with `{begins}`"))
    };
    let whole = shown("source  {\"kind\": \"hello\"");
    // The session in which the call fails is the whole one up to its call, and then
    // the lines of the second block, which begins with that call.
    let failed = shown("host    {\"kind\": \"call\"");
    let call = failed.lines().next().expect("the block has a line");
    let (before, _) = whole
        .split_once(call)
        .expect("the call stands in the whole session");
    let failed = format!("{before}{failed}");
    for (name, session) in [("whole", whole), ("failed", failed.as_str())] {
        // A source that says each line of the source, and that writes down a line of
        // the host wherever the page has one.
        let mut source = String::from(
            "say() { printf '%s\\n' \"$1\"; printf 'source  %s\\n' \"$1\" >> said; }\n\
             hear() { IFS= read -r line && printf 'host    %s\\n' \"$line\" >> said; }\n",
        );
        for line in session.lines() {
            match line.split_once("  ") {
                Some(("source", said)) => {
                    assert!(!said.contains('\''), "{said}");
                    source.push_str(&format!("say '{said}'\n"));
                }
                Some(("host", _)) => source.push_str("hear\n"),
                _ => panic!("a line of a session is the source's or the host's: {line}"),
            }
        }
        scratch.write("source.sh", &source);
        let _ = std::fs::remove_file(scratch.0.join("said"));
        let ended = cotl_with(
            &scratch.0,
            &[
                ("PATH", bin.to_str().expect("a path of UTF-8")),
                ("HOOK_TOKEN", "t"),
            ],
            &["serve", "hooks.cotl", "--", "/bin/sh", "source.sh"],
        );
        assert!(ended.status.success(), "{name}: {}", err(&ended));
        let said = std::fs::read_to_string(scratch.0.join("said")).expect("the source wrote");
        assert_eq!(said, session, "the session `{name}`");
        // The event without the token did not hold, and the host said so. The call
        // that the source could not do failed its step, with the source's code.
        let told = err(&ended);
        assert!(
            told.contains("hooks.cotl:10: failed: not_there: "),
            "{told}"
        );
        assert_eq!(
            told.contains(": failed: not_there: the client has gone\n"),
            name == "failed",
            "{told}"
        );
    }
}

/// `--pack` names one pack, and is given once for each: a file of cotl may stand
/// behind it as well as before it.
#[test]
fn a_pack_is_one_word_and_the_files_stand_where_they_like() {
    let scratch = Scratch::new("no-file");
    scratch.write("hooks.json", "{\"pack\": \"hooks\", \"version\": 1}\n");
    scratch.write("doors.json", "{\"pack\": \"doors\", \"version\": 1}\n");
    scratch.write("hooks.cotl", "let a = 1\n");
    for command in ["check", "effects"] {
        for arguments in [
            &["--pack", "hooks.json", "hooks.cotl"][..],
            &["hooks.cotl", "--pack", "hooks.json"],
            &["--pack=hooks.json", "hooks.cotl", "--pack", "doors.json"],
        ] {
            let mut words = vec![command];
            words.extend(arguments);
            let done = cotl_in(&scratch.0, &words);
            assert_eq!(done.status.code(), Some(0), "{words:?}: {}", err(&done));
        }
        // A pack that is no file of a pack is said by its name: the word behind
        // `--pack` is the pack, whatever it is.
        let done = cotl_in(&scratch.0, &[command, "--pack", "hooks.cotl", "hooks.json"]);
        assert_eq!(done.status.code(), Some(2));
        assert!(
            err(&done).starts_with("cotl: hooks.cotl: "),
            "{}",
            err(&done)
        );
        // The option without its word, and no file at all: the lines of the
        // command's use follow, and no others.
        for (arguments, said) in [
            (
                &["hooks.cotl", "--pack"][..],
                "--pack takes the file of a pack",
            ),
            (&["--pack", "hooks.json"], "no file is named"),
            (&[], "no file is named"),
        ] {
            let mut words = vec![command];
            words.extend(arguments);
            let done = cotl_in(&scratch.0, &words);
            // `check` reads the pack alone.
            if command == "check" && arguments == ["--pack", "hooks.json"] {
                assert_eq!(done.status.code(), Some(0), "{words:?}");
                assert_eq!(out(&done), "ok: 1 pack\n");
                continue;
            }
            assert_eq!(done.status.code(), Some(2), "{words:?}");
            let told = err(&done);
            assert!(
                told.starts_with(&format!(
                    "cotl {command}: {said}\nusage: cotl {command} [--json]"
                )),
                "{words:?}: {told}"
            );
            assert!(
                told.ends_with(&format!(
                    "`cotl help {command}` says what the command does.\n"
                )),
                "{words:?}: {told}"
            );
        }
    }
}

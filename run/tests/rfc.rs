//! RFC 0018 as a test: every script that the specification shows is read at the place
//! `run` with the packs of this host, and nothing is found in it. So the packs as data
//! and the specification cannot part unseen.

use cotl_core::{Files, UseError, Used, check_file};

const RFC_0018: &str =
    include_str!("../../docs/en/rfcs/0018-cotl-run-a-host-for-everyday-scripts.md");

/// The blocks of a page that are fenced as `text`, each with the line on which it begins.
fn blocks(page: &str) -> Vec<(usize, String)> {
    let mut blocks = Vec::new();
    let mut open: Option<(usize, String)> = None;
    for (at, line) in page.lines().enumerate() {
        match &mut open {
            None if line == "```text" => open = Some((at + 2, String::new())),
            None => {}
            Some(_) if line == "```" => blocks.extend(open.take()),
            Some((_, text)) => {
                text.push_str(line);
                text.push('\n');
            }
        }
    }
    blocks
}

/// Whether a block is a script: its first line that is no comment begins an item.
fn is_cotl(block: &str) -> bool {
    let first = block
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'));
    first.is_some_and(|first| {
        ["use ", "let ", "fn ", "action "]
            .iter()
            .any(|word| first.starts_with(word))
    })
}

/// The one file that a script of the specification uses, which the specification
/// does not show: a function that names the small copy of a picture.
struct Shown;

impl Files for Shown {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        if path == "lib/pictures.cotl" {
            return Ok(Used {
                name: path.to_owned(),
                text: "fn small(p) = path.join([path.parent(p), \"small\", path.name(p)])\n"
                    .to_owned(),
            });
        }
        Err(format!("no file `{path}`").into())
    }
}

#[test]
fn every_script_of_the_specification_is_read_at_the_place() {
    let host = cotl_run::host();
    let mut read = 0;
    for (line, block) in blocks(RFC_0018) {
        if !is_cotl(&block) {
            continue;
        }
        let found = check_file("script.cotl", &block, &host, &mut Shown);
        assert!(
            found.is_empty(),
            "the block at line {line}: {found:#?}\n{block}"
        );
        read += 1;
    }
    // The number is written down, so that a block that is passed over is seen.
    assert_eq!(read, 10);
}

/// The rows of the table "How a run ends": the steps of an entry, each read as the
/// body of `main`.
#[test]
fn every_row_of_the_endings_is_read_at_the_place() {
    let host = cotl_run::host();
    let start = RFC_0018
        .find("How a run ends:")
        .expect("the table of the endings");
    let rows = RFC_0018[start..]
        .lines()
        .skip_while(|line| !line.starts_with("| The entry's steps |"))
        .skip(2);
    let mut read = 0;
    for row in rows.take_while(|line| line.starts_with('|')) {
        let cell = row.strip_prefix("| ").expect("a row");
        let cell = &cell[..cell.rfind(" | ").expect("the end of the first cell")];
        // The steps stand in code ticks: the first of the cell, and each one after
        // the word `then`. What else stands in ticks is a program beside the script,
        // or its input.
        let parts: Vec<&str> = cell.split('`').collect();
        let mut steps = Vec::new();
        for at in (1..parts.len()).step_by(2) {
            if at == 1 || parts[at - 1] == ", then " {
                steps.push(parts[at]);
            }
        }
        assert!(!steps.is_empty(), "{row}");
        let source = format!("action main() {{\n  {}\n}}\n", steps.join("\n  "));
        let found = check_file("row.cotl", &source, &host, &mut Shown);
        assert!(found.is_empty(), "{row}: {found:#?}\n{source}");
        read += 1;
    }
    assert_eq!(read, 52);
}
